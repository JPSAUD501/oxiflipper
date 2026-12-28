// SPDX-License-Identifier: GPL-3.0-only

//! The screens that are no list: what is known, what is asked, what goes on and what went wrong.

use oxiflipper_design::{
    Act, Action, Commands, Content, Details, Dial, Dialing, Fact, Icon, Journey, Keyboard, List, Message, Name,
    Page as Text, Picture, Progress, Question, Row, Scroll, Turn, View,
};
use oxiflipper_ports::machine::{CardIs, Case, Charging, Power, Speeds, Start, Trouble};
use oxiflipper_ui::{
    Language, Settings as Device, Shown, Sight, keys,
    options::NoOptions,
    settings::{Alarm, Hours},
};

use crate::{
    Asks, Does, INTRO, Known, Lack, Screen, Settings, What,
    rows::{Page, Rows, Seen, name},
    say::{self, NOTHING, Short, short},
    words::*,
};

/// What it needs from a card, in bytes each second for what is written in blocks of 512. **Assumed**, until cards were
/// measured on a device.
const FAST_ENOUGH: u32 = 80_000;

/// Each version that brings something new has the name of a dolphin: see docs/design/brand.md. The boto is the one of the
/// Amazon.
const VERSION_NAME: &str = "Boto";

/// A question, for the person here and for one that a program asked for.
pub(crate) struct Asked {
    title: Word,
    icon: Icon,
    no: Word,
    yes: Word,
}

pub(crate) static FORMATS: Asked = Asked { title: FORMAT_FOR_GOOD, icon: Icon::SdCard, no: KEEP, yes: FORMAT };
pub(crate) static RESETS: Asked = Asked { title: RESET_THEM, icon: Icon::Warning, no: KEEP, yes: RESET_SHORT };
pub(crate) static WIPES: Asked = Asked { title: FOR_GOOD, icon: Icon::Trash, no: KEEP, yes: DELETE_ALL };
static DELETES_ALARM: Asked = Asked { title: FOR_GOOD, icon: Icon::Trash, no: KEEP, yes: DELETE };
static OPENS_USB: Asked = Asked { title: USE_WHILE_LOCKED, icon: Icon::Usb, no: NO, yes: ALLOW };
static OPENS_BLUETOOTH: Asked = Asked { title: USE_WHILE_LOCKED, icon: Icon::Bluetooth, no: NO, yes: ALLOW };
static ERASES_AFTER_TEN: Asked = Asked { title: DELETE_AT_10_WRONG, icon: Icon::Warning, no: NO, yes: TURN_ON };

/// What a question is about, and who wants it when that is a program.
#[derive(Default)]
pub(crate) struct Over<'a> {
    pub thing: &'a str,
    pub words: &'a str,
    pub by: &'a str,
}

impl Asked {
    pub fn show(&self, screen: &'static str, over: &Over<'_>, selected: usize, to: &mut Shown<'_>, language: Language) {
        let answers = [Action::press(self.no.of(language)), Action::press(self.yes.of(language)).commits()];
        let Over { thing, words, by } = *over;
        let question = Question { icon: self.icon, thing: Name(thing), words, by, answers: &answers, selected };
        to.view(screen, &View::new(self.title.of(language), Content::Question(question)));
    }
}

/// All of a card, as the question says it.
pub(crate) fn all_of_it(kilobytes: u64, language: Language) -> Short {
    short!("{}: {}", ALL_OF_IT_GOES.of(language), say::size(kilobytes, language).as_str())
}

/// A message that says what is there and what to do.
pub(crate) struct Notice {
    name: &'static str,
    icon: Icon,
    title: Word,
    heading: Word,
    body: Word,
    /// What OK does, and whether it writes.
    ok: Option<(Word, bool)>,
    back: Option<Word>,
    /// What Down opens.
    more: Option<Word>,
}

impl Notice {
    pub const fn new(name: &'static str, icon: Icon, title: Word, heading: Word, body: Word) -> Self {
        Self { name, icon, title, heading, body, ok: None, back: None, more: None }
    }

    pub const fn ok(self, words: Word, commits: bool) -> Self {
        Self { ok: Some((words, commits)), ..self }
    }

    pub const fn back(self, words: Word) -> Self {
        Self { back: Some(words), ..self }
    }

    pub const fn more(self, words: Word) -> Self {
        Self { more: Some(words), ..self }
    }

    pub fn show(&self, percent: Option<u8>, to: &mut Shown<'_>, language: Language) {
        let (heading, body) = (self.heading.of(language), self.body.of(language));
        let progress = percent.map(Progress::Known);
        let message = Message { picture: Picture::Icon(self.icon), heading, body, progress };
        let action = self.ok.map(|(words, commits)| {
            let action = Action::press(words.of(language));
            if commits { action.commits() } else { action }
        });
        let [back, more] = [self.back, self.more].map(|words| words.map(|words| words.of(language)));
        let view = View::new(self.title.of(language), Content::Message(message));
        to.view(self.name, &View { action, back, more, ..view });
    }
}

impl Lack {
    const fn notice(self) -> &'static Notice {
        const fn of(name: &'static str, icon: Icon, heading: Word, body: Word) -> Notice {
            Notice::new(name, icon, CARD, heading, body)
        }
        match self {
            Self::Missing => const { &of("card.missing", Icon::SdCard, CARD_MISSING, CARD_PUT_ONE_IN) },
            Self::Gone => const { &of("card.gone", Icon::Warning, CARD_GONE, CARD_PUT_BACK).back(CARD_LEAVE) },
            Self::NotRead => {
                const { &of("card.bad", Icon::Warning, CARD_NOT_READ, CARD_TRY_ANOTHER).ok(FORMAT, false) }
            }
            Self::Released { is_power_needed: false } => {
                const { &of("card.out", Icon::SdCard, TAKE_IT_OUT_NOW, TURNS_PIN_9_OFF).ok(USE_IT, true) }
            }
            Self::Released { is_power_needed: true } => {
                const { &of("card.out", Icon::SdCard, TAKE_IT_OUT_NOW, UNPLUG_PIN_9).ok(USE_IT, true) }
            }
        }
    }
}

/// What went wrong, and what can be done about it. The same reasons are said in the same words, whatever the person
/// wanted to do. When the device did not start again, the keys that do it are said, which are others with each way of
/// holding it, so no message is ready for that.
const fn trouble(does: Does, trouble: Trouble) -> Result<&'static Notice, Start> {
    const fn of(name: &'static str, title: Word, heading: Word, body: Word) -> Notice {
        Notice::new(name, Icon::Warning, title, heading, body)
    }
    const fn not_formatted(why: Word) -> Notice {
        of("card.failed", FORMAT, NOT_FORMATTED, why).ok(TRY_AGAIN, false)
    }
    const fn not_deleted(why: Word) -> Notice {
        of("wipe.failed", DELETE_ALL, NOT_DELETED, why).ok(TRY_AGAIN, false)
    }
    Ok(match (does, trouble) {
        (Does::Restart(start), _) => return Err(start),
        (Does::Format, Trouble::Locked) => const { &not_formatted(CARD_LOCKED) },
        (Does::Format, Trouble::NoCard | Trouble::OtherCard) => const { &not_formatted(CARD_GONE) },
        (Does::Format, _) => const { &not_formatted(CARD_TRY_ANOTHER) },
        (Does::Reset, _) => const { &of("reset.failed", RESET, NOT_RESET, NOTHING_MORE).ok(TRY_AGAIN, false) },
        // Once it began there is no way back from it, and how it went is told after the start.
        (Does::Wipe, Trouble::InUse) => const { &not_deleted(STILL_SAVING) },
        (Does::Wipe, _) => const { &not_deleted(NOTHING_MORE) },
        (Does::Card, _) | (_, Trouble::InUse) => const { &of("card.in-use", CARD, LEAVE_IT_IN, STILL_SAVING) },
        (_, Trouble::Full) => const { &of("card.full", SPEED, CARD_FULL, CARD_DELETE_FIRST) },
        (_, Trouble::Locked) => const { &of("card.locked", SPEED, CARD_LOCKED, CARD_ONLY_OPENS).ok(TRY_AGAIN, true) },
        (Does::Measure, _) => {
            const { &of("card.unmeasured", SPEED, NOT_MEASURED, CARD_TRY_ANOTHER).ok(TRY_AGAIN, true) }
        }
    })
}

fn show_not_restarted(start: Start, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let turn = sight.settings.turn;
    let picture = keys::held_to_restart(turn);
    let (heading, body) = (sight.say(NOT_RESTARTED), sight.say(keys::hold_to_restart(turn)));
    let message = Message { picture: Picture::Large(&picture), heading, body, progress: None };
    let title = if start == Start::Again { BATTERY } else { RECOVERY };
    to.view("restart.failed", &View::new(sight.say(title), Content::Message(message)));
}

static NOT_MEASURED_SO_FAR: Notice =
    Notice::new("card.speed", Icon::SdCard, SPEED, NOT_MEASURED_YET, WRITES_ONE_FILE).ok(MEASURE, true);
static MEASURES: Notice = Notice::new("card.measuring", Icon::SdCard, SPEED, MEASURING, LEAVE_IN).back(STOP);
static IS_FORMATTING: Notice = Notice::new("card.formatting", Icon::SdCard, FORMAT, FORMATTING, LEAVE_IN);
static IS_READY: Notice = Notice::new("card.ready", Icon::Check, FORMAT, READY, CARD_IS_EMPTY);
static IS_READY_AND_BARE: Notice =
    Notice::new("card.ready", Icon::Check, FORMAT, READY, FILES_MISSING).ok(INSTALL, true);
static WHAT_IT_IS: Notice =
    Notice::new("lock.passcode.about", Icon::Lock, PASSCODE, ARROWS_AND_OK, FORGOT_IT).ok(NEXT, false).more(MORE);
static IS_SAVED: Notice =
    Notice::new("lock.passcode.done", Icon::Check, PASSCODE, PASSCODE_SAVED, REMEMBER_IT).ok(GOT_IT, false);
static IS_REMOVED: Notice = Notice::new("lock.passcode.removed", Icon::Check, PASSCODE, PASSCODE_REMOVED, NOTHING_MORE);

/// A clock on the display, with what can be typed in it.
pub(crate) fn dial(hour: u8, minute: u8, settings: &Device) -> Dial {
    match settings.clock.hours {
        Hours::H24 => Dial::new(short!("{hour:02}:{minute:02}").as_str()),
        Hours::H12 => {
            let of_12 = say::hour_of_12(hour, settings.clock.midnight);
            Dial::new(short!("{of_12:02}:{minute:02}").as_str()).with_words(&say::HALVES, usize::from(hour >= 12))
        }
    }
}

/// The time that a dial says, if there is one.
pub(crate) fn read(dial: &Dial) -> Option<Alarm> {
    let (hour, minute) = dial.text().split_once(':')?;
    let (hour, minute) = (hour.parse::<u8>().ok()?, minute.parse().ok()?);
    let hour = match (dial.word(), hour) {
        ("", hour) => hour,
        ("AM", 0 | 12) => 0,
        ("AM", 1..12) => hour,
        ("PM", 12) => 12,
        ("PM", 1..12) => hour + 12,
        _ => return None,
    };
    Alarm::at(hour, minute)
}

/// Names, each with what is known of it, so many at once as a screen has.
fn facts<'a, const COUNT: usize>(known: &[(Word, &'a str)], language: Language) -> [Fact<'a>; COUNT] {
    let mut facts = [Fact::new("", ""); COUNT];
    for (fact, (name, value)) in facts.iter_mut().zip(known) {
        *fact = Fact::new(name.of(language), value);
    }
    facts
}

fn details(name: &'static str, title: &str, facts: &[Fact<'_>], scroll: &Scroll, to: &mut Shown<'_>) {
    to.view(name, &View::new(title, Content::Details(Details { facts, scroll })));
}

/// What the battery says, each as it is written. Without an answer all of them say nothing.
struct Written {
    charge: Short,
    state: Short,
    /// Without a cable what the device uses, and with one what the charger gives.
    flow: (Word, Short),
    health: Short,
    voltage: Short,
    temperature: Short,
    on_for: Short,
}

/// A device that uses more than this for long is soon empty, in milliamperes. As in Momentum.
const A_LOT: u16 = 100;

impl Written {
    fn new(power: Option<Power>, sight: &Sight<'_, NoOptions>) -> Self {
        let (language, settings) = (sight.language(), sight.settings);
        let nothing = Short::of(NOTHING);
        let mut written = Self {
            charge: nothing.clone(),
            state: nothing.clone(),
            flow: (USES, nothing.clone()),
            health: nothing.clone(),
            voltage: nothing.clone(),
            temperature: nothing.clone(),
            on_for: nothing,
        };
        let Some(power) = power else { return written };
        let state = match power.state {
            Charging::InUse => IN_USE,
            Charging::Charging => CHARGING,
            Charging::Full => IS_FULL,
            Charging::Held => HELD_AT,
            Charging::Resting => RESTING,
        };
        written.state = match power.state {
            Charging::Held => short!("{} {}%", state.of(language), settings.power.charge_up_to.get()),
            _ => Short::of(state.of(language)),
        };
        written.flow = match power.charger {
            Some(charger) => (CHARGER, say::charger(charger.millivolts, charger.milliamps, language)),
            None => {
                let used = power.milliamps.unsigned_abs();
                let much = if used > A_LOT { A_LOT_MORE.of(language) } else { "" };
                (USES, short!("{used}\u{a0}mA{much}"))
            }
        };
        (written.charge, written.health) = (say::percent(power.percent.into()), say::percent(power.health.into()));
        written.voltage = say::volts(power.millivolts, language);
        written.temperature = say::degrees(power.temperature, settings.advanced.units, language);
        written.on_for = say::duration(power.on_for);
        written
    }
}

fn show_battery(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let written = Written::new(known.power.flatten(), sight);
    let (flow, flows) = &written.flow;
    let has_no_answer = known.power == Some(None);
    let state = if has_no_answer { NO_ANSWER.of(language) } else { written.state.as_str() };
    let mut all = [
        (CHARGE, written.charge.as_str()),
        (STATE, state),
        (*flow, flows.as_str()),
        (HEALTH, written.health.as_str()),
        (VOLTAGE, written.voltage.as_str()),
        (TEMPERATURE, written.temperature.as_str()),
        (ON_FOR, written.on_for.as_str()),
    ];
    // What is wrong comes first.
    if has_no_answer {
        all.swap(0, 1);
    }
    details("battery.details", BATTERY.of(language), &facts::<7>(&all, language), scroll, to);
}

fn show_card(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let title = CARD.of(language);
    let Some(CardIs::InUse(card)) = &known.card else {
        return to.view("card.details", &View::new(title, Content::Loading(READING.of(language))));
    };
    let (free, all) = (say::size(card.free_kilobytes, language), say::size(card.kilobytes, language));
    let revision = short!("{}.{}", card.revision.0, card.revision.1);
    let serial = short!("{:08X}", card.serial);
    let made = short!("{:02}/{}", card.month, card.year);
    let all = [
        (NAME, card.name.as_str()),
        (FREE, free.as_str()),
        (SIZE, all.as_str()),
        (MADE_AS, card.format.as_str()),
        (MAKER, card.maker.as_str()),
        (PRODUCT, card.product.as_str()),
        (REVISION, revision.as_str()),
        (SERIAL, serial.as_str()),
        (MADE_IN, made.as_str()),
    ];
    details("card.details", title, &facts::<9>(&all, language), scroll, to);
}

/// What does not change, after all that somebody asks for who wants to help. The marks are those that the hardware was sold
/// with, as Momentum shows them. One that is only a picture there is its name here.
static MARKS: [(Word, Word); 15] = [
    (MODEL, FLIPPER_ZERO),
    (FCC_ID, FCC_NUMBER),
    (IC, IC_NUMBER),
    (MAKER, FLIPPER_DEVICES),
    (USA, FCC),
    (EUROPE, CE),
    (UK, UKCA),
    (AUSTRALIA, RCM),
    (EURASIA, EAC),
    (JAPAN, MIC),
    (CHINA, SRRC),
    (MEXICO, NOM),
    (TAIWAN, NCC),
    (ADDRESS, PHILADELPHIA),
    (ON_THE_WEB, COMPLIANCE),
];

fn show_version(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let version = short!("{} {}", sight.say(VERSION), env!("CARGO_PKG_VERSION"));
    let (picture, body) = (Picture::Act(Act::Floats), version.as_str());
    let message = Message { picture, heading: VERSION_NAME, body, progress: None };
    let more = Some(sight.say(DETAILS));
    to.view("version", &View { more, ..View::new("Oxiflipper", Content::Message(message)) });
}

fn show_about(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    const KNOWN: usize = 14;
    let language = sight.language();
    let settings = sight.settings;
    let mut texts = [NOTHING; 6];
    let [mut made, mut agents, mut own, mut apps] = [(); 4].map(|()| Short::of(NOTHING));
    if let Some(facts) = &known.facts {
        let case = match facts.case {
            Case::Unknown => NOTHING,
            Case::Black => BLACK.of(language),
            Case::White => WHITE.of(language),
            Case::Clear => CLEAR.of(language),
        };
        let (commit, radio, hardware) = (facts.commit.as_str(), facts.radio.as_str(), facts.hardware.as_str());
        texts = [commit, radio, hardware, facts.region.as_str(), case, facts.serial.as_str()];
        let free = |kilobytes: u32| short!("{kilobytes} {}", KB_FREE.of(language));
        made = say::date(facts.made, settings.clock.date);
        agents = short!("API {}", facts.api.as_str());
        own = facts.own_free_kilobytes.map_or(Short::of(USE_RESET.of(language)), free);
        apps = free(facts.apps_free_kilobytes);
    }
    let [commit, radio, hardware, region, case, serial] = texts;
    let first = [
        (DEBUG_MODE, DEBUG_ON.of(language)),
        (NAME, name(settings, known)),
        (VERSION, env!("CARGO_PKG_VERSION")),
        (MADE_ON, made.as_str()),
        (OXIFLIPPER, UNOFFICIAL.of(language)),
        (HARDWARE, hardware),
        (REGION, region),
        (CASE, case),
        (SERIAL, serial),
        (OWN_MEMORY, own.as_str()),
        (FOR_APPS, apps.as_str()),
        (COMMIT, commit),
        (FOR_AGENTS, agents.as_str()),
        (RADIO_STACK, radio),
    ];
    let mut facts = facts::<{ KNOWN + MARKS.len() }>(&first, language);
    for (fact, (name, value)) in facts[KNOWN..].iter_mut().zip(&MARKS) {
        *fact = Fact::new(name.of(language), value.of(language));
    }
    // Debug mode is told only while it is on, and before all else: it is what makes this device other than it should be.
    let facts = &facts[usize::from(!settings.system.debug)..];
    // Held upright, the whole of it has no room at the foot.
    let see_the_start = if settings.turn == Turn::Portrait { SEE_INTRO } else { SEE_THE_START };
    let action = sight.has(INTRO).then(|| Action::press(see_the_start.of(language)));
    let content = Content::Details(Details { facts, scroll });
    to.view("about", &View { action, ..View::new(ABOUT.of(language), content) });
}

fn show_speeds(speeds: &Speeds, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let say = |words| sight.say(words);
    let (read, written) = (say(READ), say(WRITTEN));
    // From what matters most to what hardly does.
    let order = [4, 5, 3, 2, 1, 0];
    let texts = order.map(|at| {
        let (block, speed) = (Speeds::BLOCKS[at], speeds.0[at]);
        let block = if block < 1024 { short!("{block}\u{a0}B") } else { short!("{}\u{a0}KB", block / 1024) };
        [
            (short!("{read} {}", block.as_str()), say::speed(speed.read)),
            (short!("{written} {}", block.as_str()), say::speed(speed.written)),
        ]
    });
    let is_good = speeds.0[order[0]].written >= FAST_ENOUGH;
    let mut facts = [Fact::new(say(IN_SHORT), say(if is_good { GOOD } else { SLOW })); 13];
    for (fact, (name, value)) in facts[1..].iter_mut().zip(texts.iter().flatten()) {
        *fact = Fact::new(name.as_str(), value.as_str());
    }
    let content = Content::Details(Details { facts: &facts, scroll });
    let action = Some(Action::press(say(REPEAT)).commits());
    to.view("card.speeds", &View { action, ..View::new(say(SPEED), content) });
}

fn show_keyboard(keyboard: &Keyboard, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let [save, space, erase, all, taken] =
        [SAVE, SPACE, DELETE, ALL_LETTERS, NAME_IN_USE].map(|words| sight.say(words));
    let words = Commands { save, space, erase, all, taken };
    to.view("name.type", &View::new(sight.say(NAME), Content::Keyboard { keyboard, words }));
}

impl Settings {
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words| sight.say(words), sight.language());
        if let Some(lack) = self.lack() {
            return lack.notice().show(None, to, language);
        }
        let (notice, percent) = match &self.screen {
            Screen::List(page, item) => return self.show_list(*page, *item, to, sight),
            Screen::Time { dial, began, what } => {
                let (name, title, ok) = match what {
                    What::Clock => ("clock.time", TIME, Action::press(say(SET)).commits()),
                    What::Alarm | What::NewAlarm => ("alarm.time", RINGS_AT, Action::press(say(SAVE)).commits()),
                };
                let time = read(dial);
                let note = if time.is_some() { "" } else { say(NO_SUCH_TIME) };
                // Looking at the clock never sets it back.
                let done = Action::press(say(DONE));
                let action = time.map(|time| if Some(time) == *began { done } else { ok });
                let content = Content::Dial(Dialing { dial, unit: "", note });
                return to.view(name, &View { action, ..View::new(say(title), content) });
            }
            Screen::Points(dial) => {
                let content = Content::Dial(Dialing { dial, unit: "", note: "" });
                let action = Some(Action::press(say(SAVE)));
                return to.view("dolphin.points", &View { action, ..View::new(say(POINTS), content) });
            }
            Screen::Typing(keyboard) => return show_keyboard(keyboard, to, sight),
            Screen::Battery(scroll) => return show_battery(&self.known, scroll, to, sight),
            Screen::Card(scroll) => return show_card(&self.known, scroll, to, sight),
            Screen::About(None) => return show_version(to, sight),
            Screen::About(Some(scroll)) => return show_about(&self.known, scroll, to, sight),
            Screen::Speeds(speeds, scroll) => return show_speeds(speeds, scroll, to, sight),
            Screen::Asks(asks, selected) => return self.show_question(asks, *selected, to, sight),
            Screen::Goes(Does::Wipe, percent) => {
                let journey = Journey { heading: say(DELETING_ALL), body: say(LEAVE_IT_ON), percent: *percent };
                return to.view("wiping", &View::new("", Content::Journey(journey)));
            }
            Screen::Goes(Does::Reset | Does::Restart(_) | Does::Card | Does::Measure, _) => {
                return to.view("restarting", &View::new("", Content::Loading(say(RESTARTING))));
            }
            Screen::Recovery(scroll) => {
                let turn = sight.settings.turn;
                let action = Some(Action::hold(say(RESTART)));
                let page = Content::Page(Text::new(sight.say(keys::in_the_recovery(turn)), scroll));
                let title = say(if turn == Turn::Portrait { RECOVERY_SHORT } else { RECOVERY });
                return to.view("recovery", &View { action, ..View::new(title, page) });
            }
            Screen::Rules(scroll) => {
                let action = Some(Action::press(say(NEXT)));
                let page = Content::Page(Text::new(say(GUIDE), scroll));
                return to.view("lock.passcode.more", &View { action, ..View::new(say(PASSCODE), page) });
            }
            Screen::Code(asking) => return asking.show(to, sight),
            Screen::Out => {
                let is_power_needed = self.known.card == Some(CardIs::Released { is_power_needed: true });
                (Lack::Released { is_power_needed }.notice(), None)
            }
            Screen::Speed(None) => (&NOT_MEASURED_SO_FAR, None),
            Screen::Speed(Some(percent)) => (&MEASURES, Some(*percent)),
            Screen::Goes(Does::Format, percent) => (&IS_FORMATTING, Some(*percent)),
            Screen::Ready { puts_back } => (if *puts_back { &IS_READY_AND_BARE } else { &IS_READY }, None),
            Screen::Trouble(does, why) => match trouble(*does, *why) {
                Ok(notice) => (notice, None),
                Err(start) => return show_not_restarted(start, to, sight),
            },
            Screen::Guide => (&WHAT_IT_IS, None),
            Screen::Saved => (&IS_SAVED, None),
            Screen::Removed => (&IS_REMOVED, None),
        };
        notice.show(percent, to, language);
    }

    fn show_list(&self, page: Page, item: crate::Item, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let say = |words| sight.say(words);
        let has = |screen: &str| sight.has(screen);
        let seen = Seen { settings: sight.settings, known: &self.known, alarms: &self.alarms, has: &has };
        let (selected, _) = seen.find(page, item);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(item) = seen.rows(page).nth(at) {
                let is_selected = at == selected;
                let rows = Rows {
                    sight,
                    known: &self.known,
                    alarms: &self.alarms,
                    page,
                    alarm: self.alarm,
                    note: self.note.as_ref().filter(|_| is_selected),
                    is_short: !is_selected && sight.settings.turn == Turn::Portrait,
                };
                rows.show(item, show);
            }
        };
        let empty = Message {
            picture: Picture::Icon(Icon::Clock),
            heading: say(NONE_YET),
            body: say(RINGS_IN_SILENCE),
            progress: None,
        };
        let empty = (page == Page::Alarms).then_some(empty);
        let action = empty.is_some().then_some(Action::press(say(NEW)));
        let list = List { count: seen.rows(page).count(), selected, row: &row, empty };
        to.view(page.name(), &View { action, ..View::new(say(page.title()), Content::List(list)) });
    }

    fn show_question(&self, asks: &Asks, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (settings, language) = (sight.settings, sight.language());
        let say = |words| sight.say(words);
        let thing = name(settings, &self.known);
        let text;
        let (question, screen, over) = match asks {
            Asks::DeleteAlarm => {
                let alarm = self.alarms.get(self.alarm).unwrap_or(Alarm::FIRST);
                let time = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                text = short!("{}, {}", time.as_str(), say(say::repeats(alarm.days).1));
                (&DELETES_ALARM, "alarm.delete", Over { thing: text.as_str(), ..Over::default() })
            }
            Asks::Format => {
                let over = match &self.known.card {
                    Some(CardIs::InUse(card)) => {
                        text = all_of_it(card.kilobytes - card.free_kilobytes.min(card.kilobytes), language);
                        Over { thing: card.name.as_str(), words: text.as_str(), by: "" }
                    }
                    Some(CardIs::NotRead) => Over { thing: say(CARD), ..Over::default() },
                    _ => return to.view("card.format", &View::new(say(FORMAT), Content::Loading(say(READING)))),
                };
                (&FORMATS, "card.format", over)
            }
            Asks::Reset => (&RESETS, "reset", Over { thing, words: say(ALL_BUT_CARD), by: "" }),
            Asks::Wipe => {
                let has_no_card = self.known.card == Some(CardIs::None);
                let words = say(if has_no_card { ALL_WITHOUT_CARD } else { ALL_AND_CARD });
                (&WIPES, "wipe", Over { thing, words, by: "" })
            }
            Asks::Usb => (&OPENS_USB, "lock.link", Over { thing: say(USB), words: say(WORKS_WHILE_LOCKED), by: "" }),
            Asks::Bluetooth => {
                (&OPENS_BLUETOOTH, "lock.link", Over { thing: say(BLUETOOTH), words: say(WORKS_WHILE_LOCKED), by: "" })
            }
            Asks::EraseAfterTen => {
                (&ERASES_AFTER_TEN, "lock.erase", Over { thing: say(CARD_AND_ALL), ..Over::default() })
            }
        };
        question.show(screen, &over, selected, to, language);
    }
}
