// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks about the settings and the alarms, which has its answer at once and needs no screen. It has the words
//! of every setting of all areas, so the firmware has this file as a piece that comes from the card for one answer.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_protocol::{
    Written,
    oxi::{
        self, AlarmListResult, AlarmSave, ProblemCode, Reply, Request, SettingCounts, SettingsGetResult,
        SettingsGetResultKind, SettingsListResult, SettingsListResultListed, SettingsSet, SettingsSetResult,
    },
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    App, Both, Options as _, Shell, Unchanged, Wrong,
    options::{Counts, Described as _, Kind, LONGEST, Plain, Setting, Unset},
    settings::{Alarm, Alarms, Days},
};

use crate::{
    counter::AboutSettings,
    news::{ALARMS, Key},
    say,
};

/// How many settings one answer has.
const LISTED: usize = 6;
type Value = Text<LONGEST>;

/// Answers what a program asks about the settings and the alarms, whatever screen is on. `give` gets the answer once, or
/// nobody gets one and the reason comes back. `now` is for when an alarm rings.
///
/// The settings of every area are in it, because the shell has them all.
pub fn answer<A: App>(
    shell: &mut Shell<A>,
    request: &Request<'_>,
    now: Stamp,
    give: &mut dyn FnMut(Written<Reply<'_>>),
) -> Result<(), ProblemCode> {
    let request = &request.read_for::<AboutSettings>().map_err(|_| ProblemCode::Invalid)?;
    let give = &mut |reply: Reply<'_>| give(reply.by::<AboutSettings>());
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
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

fn page_of<'g>(group: &'g str, setting: &Setting<'_>) -> &'g str {
    if setting.page.is_empty() { group } else { setting.page }
}

fn list<A: App>(shell: &Shell<A>, page: &str, after: usize, give: &mut dyn FnMut(Reply<'_>)) {
    let mut found: [(Key, Text<48>); LISTED] = core::array::from_fn(|_| Default::default());
    let mut count = 0_usize;
    shell.each_setting(&mut |group, setting| {
        if group == ALARMS || !page.is_empty() && page != page_of(group, setting) {
            return;
        }
        if let Some(place) = count.checked_sub(after).and_then(|at| found.get_mut(at)) {
            *place = (Text::from_format(format_args!("{group}.{}", setting.key)), Text::of(setting.now));
        }
        count += 1;
    });
    let mut listed = [SettingsListResultListed::default(); LISTED];
    for (to, (key, value)) in listed.iter_mut().zip(&found) {
        let words = Shell::<A>::words_of(key.as_str()).map_or("", |words| words.of.0);
        *to = SettingsListResultListed { key: key.as_str(), words, value: value.as_str() };
    }
    let has = count.saturating_sub(after).min(LISTED);
    let next = if after + has < count { (after + has) as u32 } else { 0 };
    give(Reply::SettingsList(SettingsListResult { settings: &listed[..has], next }));
}

fn find<A: App>(shell: &Shell<A>, key: &str, give: &mut dyn FnMut(Reply<'_>)) -> Result<(), ProblemCode> {
    let group = group_of(key)?;
    let Both(english, portuguese) = Shell::<A>::words_of(key).ok_or(ProblemCode::NotFound)?.of;
    shell.find_setting(key, &mut |setting| {
        let mut choices = Text::<256>::default();
        let (mut least, mut most) = (Text::<8>::default(), Text::<8>::default());
        let mut each_step = 0;
        let kind = match setting.kind {
            Kind::Switch => SettingsGetResultKind::Switch,
            Kind::Choice(names) => {
                for (at, choice) in names.iter().enumerate() {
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
            english,
            portuguese,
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
    Ok(())
}

/// The alarms are no setting for a program.
fn group_of(key: &str) -> Result<&str, ProblemCode> {
    key.split_once('.').map(|(group, _)| group).filter(|group| *group != ALARMS).ok_or(ProblemCode::NotFound)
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
    group_of(key)?;
    let mut found = None;
    shell.find_setting(key, &mut |setting| found = Some((Text::of(setting.now), counts(setting.counts))));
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
    let mut is_changed = false;
    for (at, row) in Alarms::TABLE.rows.iter().enumerate() {
        let is_new = |after: &Plain<'_>| shell.settings.alarms.value(at) != Some(*after);
        let Some(after) = alarms.value(at).filter(is_new) else { continue };
        let mut text = Text::<12>::default();
        row.kind.say(after, &mut |after| text = Text::of(after));
        set(shell, Key::from_format(format_args!("{ALARMS}.{}", row.key)).as_str(), Some(text.as_str()))?;
        is_changed = true;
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
