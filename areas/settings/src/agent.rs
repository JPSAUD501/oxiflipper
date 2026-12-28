// SPDX-License-Identifier: GPL-3.0-only

//! What a paired agent asks for here. What takes a while is a screen that does it, as with every area: see
//! [`Settings::ask_for`]. A setting and an alarm have their answer at once: see [`answer`].

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_ports::machine::{CardFacts, CardIs, Charging, Power, Speeds};
use oxiflipper_protocol::oxi::{
    self, AlarmAnswerAnswer, AlarmAnswerResult, AlarmListResult, AlarmSave, BatteryReadResult, BatteryReadResultState,
    CardFormatResult, CardMeasureResult, CardMeasureResultSpeed, CardReadResult, CardReadResultState,
    CardReleaseResult, CardUseResult, JobFound, Operation, ProblemCode, Reply, Request, SettingCounts,
    SettingsGetResult, SettingsGetResultKind, SettingsListResult, SettingsListResultListed, SettingsSet,
    SettingsSetResult,
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    App, Options as _, Settings as Device, Shell, Stays, Unchanged, Wrong,
    options::{Counts, Kind, LONGEST, Setting, Unset},
    settings::{Alarm, Alarms, Days},
};

use crate::{
    Does, Ringer, Screen, Settings, Topic, Work,
    rows::{Item, Page},
    say,
    work::Also,
};

/// What a program wants to know once it is over.
#[derive(Stays)]
pub(crate) struct Wanted {
    operation: Operation,
    charge_up_to: u32,
    /// As the first word about the card says it, which is before it is formatted.
    free_before: Option<u32>,
    /// "8.5".
    revision: Text<8>,
    speeds: [CardMeasureResultSpeed; Speeds::BLOCKS.len()],
    pub also: Also,
}

impl Wanted {
    pub fn see(&mut self, card: &CardIs) {
        let facts = if let CardIs::InUse(facts) = card { Some(facts) } else { None };
        self.free_before.get_or_insert(facts.map_or(0, |facts| short(facts.free_kilobytes)));
        if let Some(CardFacts { revision: (whole, part), .. }) = facts {
            self.revision = Text::from_format(format_args!("{whole}.{part}"));
        }
    }

    pub fn measured(&mut self, speeds: &Speeds) {
        for (to, (block, speed)) in self.speeds.iter_mut().zip(Speeds::BLOCKS.into_iter().zip(speeds.0)) {
            *to = CardMeasureResultSpeed { block: block.into(), written: speed.written, read: speed.read };
        }
    }
}

/// A card has less than four terabytes.
fn short(kilobytes: u64) -> u32 {
    u32::try_from(kilobytes).unwrap_or(u32::MAX)
}

const fn state_of(card: &CardIs) -> Option<CardReadResultState> {
    Some(match card {
        CardIs::None => return None,
        CardIs::Starting => CardReadResultState::Starting,
        CardIs::NotRead => CardReadResultState::NotRead,
        CardIs::Released { .. } => CardReadResultState::Released,
        CardIs::InUse(_) => CardReadResultState::InUse,
    })
}

impl Settings {
    /// The screen that does what a program asked for.
    pub(crate) fn ask_for(&mut self, request: &Request<'_>, settings: &Device) -> Result<(), ProblemCode> {
        let on_card = |item| Screen::List(Page::Card, item);
        let (screen, work) = match request {
            Request::BatteryRead => (Screen::Battery(<_>::default()), Work::Read(Topic::Power)),
            Request::CardRead => (Screen::Card(<_>::default()), Work::Read(Topic::Card)),
            Request::CardRelease => (on_card(Item::TakeOut), Work::Release),
            Request::CardUse => (on_card(Item::UseCard), Work::TakeBack),
            Request::CardMeasure => (Screen::Speed(Some(0)), Work::Measure),
            // One that cannot be read has no serial number to say.
            Request::CardFormat(asked) => {
                let serial = (asked.serial != 0).then_some(asked.serial);
                (Screen::Goes(Does::Format, 0), Work::Format { serial })
            }
            Request::DeviceReset => (Screen::Goes(Does::Reset, 0), Work::Reset),
            Request::DeviceWipe => (Screen::Goes(Does::Wipe, 0), Work::Wipe),
            _ => return Err(ProblemCode::Unsupported),
        };
        let wanted = Wanted {
            operation: request.operation().ok_or(ProblemCode::Unsupported)?,
            charge_up_to: settings.power.charge_up_to.get().unsigned_abs(),
            free_before: None,
            revision: Text::default(),
            speeds: Default::default(),
            also: Also::default(),
        };
        (self.screen, self.doing) = (screen, Some(work));
        (self.wanted, self.alarms) = (Some(wanted), settings.alarms);
        Ok(())
    }

    pub(crate) fn job_found(&self) -> JobFound<'_> {
        let Some(wanted) = &self.wanted else { return JobFound::Unknown };
        let card = self.known.card.as_ref();
        let state = card.and_then(state_of);
        let found = match wanted.operation {
            Operation::BatteryRead => {
                self.known.power.flatten().map(|power| JobFound::BatteryRead(battery(power, wanted.charge_up_to)))
            }
            Operation::CardRead => state.map(|state| {
                JobFound::CardRead(match card {
                    Some(CardIs::InUse(card)) => CardReadResult {
                        state,
                        name: card.name.as_str(),
                        format: card.format.as_str(),
                        kilobytes: short(card.kilobytes),
                        free_kilobytes: short(card.free_kilobytes),
                        maker: card.maker.as_str(),
                        product: card.product.as_str(),
                        revision: wanted.revision.as_str(),
                        serial: card.serial,
                        made_in_month: card.month.into(),
                        made_in_year: card.year.into(),
                        trash_count: wanted.also.trash_things,
                        trash_kilobytes: short(wanted.also.trash_bytes.div_ceil(1000)),
                        is_locked: card.is_locked,
                        is_blocked: wanted.also.is_blocked,
                    },
                    _ => CardReadResult { state, ..CardReadResult::default() },
                })
            }),
            Operation::CardRelease => state.map(|state| JobFound::CardRelease(CardReleaseResult { state })),
            Operation::CardUse => state.map(|state| JobFound::CardUse(CardUseResult { state })),
            // What was not measured is not there.
            Operation::CardMeasure => (wanted.speeds[0].block > 0)
                .then_some(JobFound::CardMeasure(CardMeasureResult { speeds: &wanted.speeds })),
            Operation::CardFormat => match card {
                Some(CardIs::InUse(card)) => Some(JobFound::CardFormat(CardFormatResult {
                    free_kilobytes_before: wanted.free_before.unwrap_or(0),
                    free_kilobytes_after: short(card.free_kilobytes),
                })),
                _ => None,
            },
            Operation::DeviceReset => Some(JobFound::DeviceReset),
            Operation::DeviceWipe => Some(JobFound::DeviceWipe),
            _ => None,
        };
        found.unwrap_or(JobFound::Unknown)
    }
}

fn battery(power: Power, charge_up_to: u32) -> BatteryReadResult {
    let state = match power.state {
        Charging::InUse => BatteryReadResultState::InUse,
        Charging::Charging => BatteryReadResultState::Charging,
        Charging::Full => BatteryReadResultState::Full,
        Charging::Held => BatteryReadResultState::Held,
        Charging::Resting => BatteryReadResultState::Resting,
    };
    let flow = u32::from(power.milliamps.unsigned_abs());
    let (milliamps_in, milliamps_out) = if power.milliamps > 0 { (flow, 0) } else { (0, flow) };
    BatteryReadResult {
        percent: power.percent.into(),
        state,
        millivolts: power.millivolts.into(),
        milliamps_in,
        milliamps_out,
        tenths_of_a_degree: power.temperature.unsigned_abs().into(),
        is_below_zero: power.temperature < 0,
        health_percent: power.health.into(),
        charge_up_to,
        on_for_seconds: power.on_for,
    }
}

/// How many settings one answer has.
const LISTED: usize = 6;
/// Longer than the name of any setting with its group.
pub(crate) type Key = Text<48>;
type Value = Text<LONGEST>;

/// Answers what a program asks about the settings and the alarms, and turns the device off for one, whatever screen is on. `give` gets the answer once,
/// or nobody gets one and the reason comes back. `now` is for when an alarm rings.
///
/// The settings of every area are in it, because the shell has them all.
pub fn answer<A: App>(
    (shell, ringer): (&mut Shell<A>, &mut Ringer),
    request: &Request<'_>,
    now: Stamp,
    give: &mut dyn FnMut(Reply<'_>),
) -> Result<(), ProblemCode> {
    match request {
        Request::SettingsList(asked) => list(shell, asked.page, asked.after as usize, give),
        Request::SettingsGet(asked) => find(shell, asked.key, give)?,
        Request::SettingsSet(asked) => give(Reply::SettingsSet(change(shell, asked)?.as_message())),
        Request::AlarmList => {
            let alarms = shell.settings.alarms;
            let days: [_; Alarms::MOST] = core::array::from_fn(|at| alarms.get(at).map(|alarm| write_days(alarm.days)));
            let mut all = [oxi::Alarm::default(); Alarms::MOST];
            let count = alarms.count();
            for (at, (to, days)) in all.iter_mut().zip(&days).enumerate() {
                if let (Some(alarm), Some(days)) = (alarms.get(at), days) {
                    *to = as_message(at, alarm, days.as_str(), now);
                }
            }
            give(Reply::AlarmList(AlarmListResult { alarms: &all[..count] }));
        }
        Request::AlarmSave(asked) => {
            let alarm = read_alarm(asked).map_err(|wrong| shell.refuses(wrong))?;
            let mut alarms = shell.settings.alarms;
            let at = asked.number.checked_sub(1).map(|at| at as usize);
            if at.is_some_and(|at| at >= alarms.count()) {
                return Err(ProblemCode::NotFound);
            }
            let at = alarms.put(at, alarm).ok_or(ProblemCode::Full)?;
            keep(shell, &alarms)?;
            give(Reply::AlarmSave(as_message(at, alarm, write_days(alarm.days).as_str(), now)));
        }
        Request::AlarmDelete(asked) => {
            let mut alarms = shell.settings.alarms;
            let at = asked.number.checked_sub(1).ok_or(ProblemCode::NotFound)? as usize;
            let alarm = alarms.remove(at).ok_or(ProblemCode::NotFound)?;
            keep(shell, &alarms)?;
            give(Reply::AlarmDelete(as_message(at, alarm, write_days(alarm.days).as_str(), now)));
        }
        Request::AlarmAnswer(asked) => {
            let rings_in = ringer.answer(shell, asked.answer == AlarmAnswerAnswer::Later, now)?;
            give(Reply::AlarmAnswer(AlarmAnswerResult { rings_in }));
        }
        // The answer goes out while the display still says goodbye.
        Request::DeviceOff => {
            shell.turn_off_for_program()?;
            give(Reply::DeviceOff);
        }
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

/// The alarms have operations of their own, and what they are kept as says nothing to anybody.
pub(crate) const ALARMS: &str = "alarms";

fn page_of(group: &'static str, setting: &Setting<'_>) -> &'static str {
    if setting.page.is_empty() { group } else { setting.page }
}

fn list<A: App>(shell: &Shell<A>, page: &str, after: usize, give: &mut dyn FnMut(Reply<'_>)) {
    let mut found: [(Key, &'static str, Text<48>); LISTED] = core::array::from_fn(|_| Default::default());
    let mut count = 0_usize;
    shell.each_setting(&mut |group, setting| {
        if group == ALARMS || !page.is_empty() && page != page_of(group, setting) {
            return;
        }
        if let Some(place) = count.checked_sub(after).and_then(|at| found.get_mut(at)) {
            let key = Text::from_format(format_args!("{group}.{}", setting.key));
            *place = (key, setting.words.0, Text::of(setting.now));
        }
        count += 1;
    });
    let mut listed = [SettingsListResultListed::default(); LISTED];
    for (to, (key, words, value)) in listed.iter_mut().zip(&found) {
        *to = SettingsListResultListed { key: key.as_str(), words, value: value.as_str() };
    }
    let has = count.saturating_sub(after).min(LISTED);
    let next = if after + has < count { (after + has) as u32 } else { 0 };
    give(Reply::SettingsList(SettingsListResult { settings: &listed[..has], next }));
}

fn find<A: App>(shell: &Shell<A>, key: &str, give: &mut dyn FnMut(Reply<'_>)) -> Result<(), ProblemCode> {
    let mut is_there = false;
    shell.each_setting(&mut |group, setting| {
        if key.split_once('.') != Some((group, setting.key)) || group == ALARMS {
            return;
        }
        is_there = true;
        let mut choices = Text::<256>::default();
        let (mut least, mut most) = (Text::<8>::default(), Text::<8>::default());
        let mut each_step = 0;
        let kind = match setting.kind {
            Kind::Switch => SettingsGetResultKind::Switch,
            Kind::Choice(give) => {
                for (at, (choice, _)) in (0..).map_while(give).enumerate() {
                    let _ = write!(choices, "{}{choice}", if at > 0 { " " } else { "" });
                }
                SettingsGetResultKind::Choice
            }
            Kind::Number { least: from, most: to, step } => {
                (least, most) = (Text::from_format(format_args!("{from}")), Text::from_format(format_args!("{to}")));
                each_step = step.unsigned_abs();
                SettingsGetResultKind::Number
            }
            Kind::Text { .. } => SettingsGetResultKind::Text,
            Kind::Color => SettingsGetResultKind::Color,
        };
        give(Reply::SettingsGet(SettingsGetResult {
            key,
            page: page_of(group, setting),
            english: setting.words.0,
            portuguese: setting.words.1,
            kind,
            value: setting.now,
            first: setting.first,
            choices: choices.as_str(),
            least: least.as_str(),
            most: most.as_str(),
            step: each_step,
            counts: counts(setting.counts),
            is_only_for_person: setting.is_only_for_person,
        }));
    });
    if is_there { Ok(()) } else { Err(ProblemCode::NotFound) }
}

const fn counts(from: Counts) -> SettingCounts {
    match from {
        Counts::AtOnce => SettingCounts::AtOnce,
        Counts::NextConnection => SettingCounts::NextConnection,
        Counts::NextStart => SettingCounts::NextStart,
    }
}

struct Changed {
    before: Value,
    after: Value,
    counts: SettingCounts,
}

impl Changed {
    fn as_message(&self) -> SettingsSetResult<'_> {
        SettingsSetResult { before: self.before.as_str(), after: self.after.as_str(), counts: self.counts }
    }
}

fn value_of<A: App>(shell: &Shell<A>, key: &str) -> Result<(Value, SettingCounts), ProblemCode> {
    let mut found = None;
    shell.each_setting(&mut |group, setting| {
        if key.split_once('.') == Some((group, setting.key)) && group != ALARMS {
            found = Some((Text::of(setting.now), counts(setting.counts)));
        }
    });
    found.ok_or(ProblemCode::NotFound)
}

fn change<A: App>(shell: &mut Shell<A>, asked: &SettingsSet<'_>) -> Result<Changed, ProblemCode> {
    let (before, counts) = value_of(shell, asked.key)?;
    if !asked.was.is_empty() && asked.was != before.as_str() {
        return Err(ProblemCode::Changed);
    }
    set(shell, asked.key, (!asked.is_first).then_some(asked.value))?;
    let (after, _) = value_of(shell, asked.key)?;
    Ok(Changed { before, after, counts })
}

fn set<A: App>(shell: &mut Shell<A>, key: &str, to: Option<&str>) -> Result<(), ProblemCode> {
    let Err(why) = shell.change_for_program(key, to) else { return Ok(()) };
    Err(match why {
        Unchanged::NotNow(code) => code,
        Unchanged::Unset(Unset::NotFound) => ProblemCode::NotFound,
        Unchanged::Unset(Unset::Invalid(_)) => shell.refuses(Wrong::value("value")),
        Unchanged::Unset(Unset::OnlyForPerson(_)) => ProblemCode::Refused,
    })
}

/// Changes the alarms as a program changes any setting, so the display shows that one did.
fn keep<A: App>(shell: &mut Shell<A>, alarms: &Alarms) -> Result<(), ProblemCode> {
    type Kept = [(&'static str, Text<12>); Alarms::MOST];
    let kept = |alarms: &Alarms| {
        let mut kept: Kept = core::array::from_fn(|_| Default::default());
        let mut places = kept.iter_mut();
        alarms.each(&mut |setting| {
            if let Some(place) = places.next() {
                *place = (setting.key, Text::of(setting.now));
            }
        });
        kept
    };
    let before = kept(&shell.settings.alarms);
    let mut is_changed = false;
    for ((key, after), (_, before)) in kept(alarms).iter().zip(&before) {
        if after != before {
            set(shell, Key::from_format(format_args!("{ALARMS}.{key}")).as_str(), Some(after.as_str()))?;
            is_changed = true;
        }
    }
    if is_changed {
        // One that only went to another place is still put off.
        shell.settings.alarms = *alarms;
    }
    Ok(())
}

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

fn write_days(days: Days) -> Text<32> {
    let mut written = Text::default();
    for (_, day) in DAYS.iter().enumerate().filter(|(at, _)| days.has(*at)) {
        let _ = write!(written, "{}{day}", if written.as_str().is_empty() { "" } else { " " });
    }
    written
}

/// There is none for a time or a day that does not exist.
fn read_alarm(asked: &AlarmSave<'_>) -> Result<Alarm, Wrong> {
    let hour = u8::try_from(asked.hour).ok().filter(|hour| *hour < 24).ok_or(Wrong::value("hour"))?;
    let minute = u8::try_from(asked.minute).ok().and_then(|minute| Alarm::at(hour, minute));
    let mut alarm = minute.ok_or(Wrong::value("minute"))?;
    for day in asked.days.split_whitespace() {
        let at = DAYS.iter().position(|other| *other == day).ok_or(Wrong::value("days"))?;
        // To say one twice does not take it away.
        alarm.days = if alarm.days.has(at) { alarm.days } else { alarm.days.turned(at) };
    }
    alarm.is_on = !asked.is_off;
    Ok(alarm)
}

fn as_message(at: usize, alarm: Alarm, days: &str, now: Stamp) -> oxi::Alarm<'_> {
    oxi::Alarm {
        number: at as u32 + 1,
        hour: alarm.hour().into(),
        minute: alarm.minute().into(),
        days,
        is_off: !alarm.is_on,
        rings_in: say::rings_in(alarm, now).unwrap_or(0),
    }
}
