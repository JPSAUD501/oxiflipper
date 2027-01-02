// SPDX-License-Identifier: GPL-3.0-only

//! What there is of the settings without a card: one page, in the firmware, because the others come from the card. It has
//! what a person cannot do without, in the order of the large pages, and it says what the card is for.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, List, Name, Row as Shows, Scroll, Signal, Touch, Turn, leap, step,
};
use oxiflipper_ports::machine::Start;
use oxiflipper_ui::{
    At, Both, Change, Choice, Code, Door, End, Ending, Language, Nature, Note, Now, Returned, Says, SdCard,
    Settings as Device, Shown, Sight, Sign, Spot, Stays, Step, To, Told, Wish,
    options::{Kind, NoOptions, Place},
    settings::LockAfter,
};

use crate::{
    Around, Found, Page, Screen, Settings,
    always::*,
    passcode::{After, Asking, Given, IS_REMOVED, IS_SAVED},
    restart,
    rows::Item,
    say::{Short, percent, short},
    work::Work,
};

/// The number of this part, which is the last one.
pub(crate) const PLAIN: u8 = 2;

#[derive(Stays)]
pub(crate) enum Plain {
    List(Row),
    /// How many keys a new passcode has.
    Length(usize),
    Code(Asking),
    Saved,
    Removed,
    /// What the card is for.
    Card,
    Recovery(Scroll),
    Restarts,
    NotRestarted,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub(crate) enum Row {
    Light,
    Sound,
    Volume,
    Vibration,
    LockAfter,
    Passcode,
    RemovePasscode,
    TurnOff,
    Bluetooth,
    /// Without one there is nothing else to open.
    Card,
    Language,
    Recovery,
    All,
}

const ROWS: [Row; 13] = [
    Row::Light,
    Row::Sound,
    Row::Volume,
    Row::Vibration,
    Row::LockAfter,
    Row::Passcode,
    Row::RemovePasscode,
    Row::TurnOff,
    Row::Bluetooth,
    Row::Card,
    Row::Language,
    Row::Recovery,
    Row::All,
];

/// What a [`Row`] is, whatever the device is like.
struct Line {
    name: Always,
    /// The same where that has no room.
    short: Always,
    has: Has,
}

enum Has {
    Setting(Place),
    /// One of a few, by their words.
    Choice(Place, &'static [Both]),
    Opens,
    /// As long as it is held.
    TurnsOff,
}

/// In the order of [`Row`].
static LINES: [Line; ROWS.len()] = {
    const fn setting(name: Always, short: Always, of: &str) -> Line {
        Line { name, short, has: Has::Setting(Place::of::<Device>(of)) }
    }
    const fn choice<C: Choice>(name: Always, short: Always, of: &str) -> Line {
        Line { name, short, has: Has::Choice(Place::of::<Device>(of), C::WORDS) }
    }
    const fn opens(name: Always, short: Always) -> Line {
        Line { name, short, has: Has::Opens }
    }
    [
        setting(DISPLAY_LIGHT, LIGHT, "display.light"),
        setting(SOUND, SOUND, "device.sound"),
        setting(VOLUME, VOLUME, "speaker.volume"),
        setting(VIBRATION, VIBRATION, "vibration.on"),
        choice::<LockAfter>(LOCK_AFTER, AFTER, "lock.after"),
        opens(PASSCODE, PASSCODE),
        opens(REMOVE_PASSCODE, REMOVE_SHORT),
        Line { name: TURN_OFF, short: TURN_OFF, has: Has::TurnsOff },
        setting(BLUETOOTH, BLUETOOTH, "connection.bluetooth"),
        opens(CARD, CARD_SHORT),
        choice::<Language>(LANGUAGE, LANGUAGE, "device.language"),
        opens(RECOVERY, RECOVERY_SHORT),
        opens(ALL_SETTINGS, ALL_SHORT),
    ]
};

impl Row {
    const fn line(self) -> &'static Line {
        &LINES[self as usize]
    }

    /// The pin of the motor has other work here, so the setting does nothing.
    fn is_idle(self, settings: &Device) -> bool {
        self == Self::Vibration && settings.look.has_color
    }
}

/// Where a name of the large pages leads on this one. What is not here needs the card, and that is said in its place.
const ENTRIES: [(&str, Row); 8] = [
    ("", Row::Light),
    ("display", Row::Light),
    ("sound", Row::Sound),
    ("lock", Row::LockAfter),
    ("battery", Row::TurnOff),
    ("battery.off", Row::TurnOff),
    ("card", Row::Card),
    ("language", Row::Language),
];

static CARD_MESSAGE: Note<Always> = Note::new("plain.card", Sign::Icon(Icon::SdCard), CARD, CARD_MISSING, CARD_IS_FOR);

/// What decides which rows are there.
#[derive(Clone, Copy)]
struct Seen {
    has_sound: bool,
    has_code: bool,
    has_bluetooth: bool,
    has_card: bool,
}

impl Seen {
    fn new(settings: &Device, has_bluetooth: bool, card: Option<SdCard>) -> Self {
        Self {
            has_sound: settings.sound.is_some(),
            has_code: settings.code.is_some(),
            has_bluetooth,
            has_card: !matches!(card, None | Some(SdCard::Missing)),
        }
    }

    fn rows(self) -> impl Iterator<Item = Row> {
        ROWS.into_iter().filter(move |row| match row {
            Row::Sound => self.has_sound,
            Row::RemovePasscode => self.has_code,
            Row::Bluetooth => self.has_bluetooth,
            Row::Card => !self.has_card,
            Row::All => self.has_card,
            _ => true,
        })
    }

    /// Where a row is by now, or the one that took its place, and what is there.
    fn find(self, wanted: Row) -> (usize, Row) {
        let before = self.rows().take_while(|row| (*row as u8) < wanted as u8).count();
        let at = before.min(self.rows().count().saturating_sub(1));
        (at, self.rows().nth(at).unwrap_or(wanted))
    }
}

const CONNECTION: &str = "connection";

/// The code of this page.
pub(crate) struct Small;

impl Small {
    fn go(area: &mut Settings, to: Plain, change: Change) -> Step {
        area.go(Screen::Plain(to));
        change.into()
    }

    /// From any screen to the row that led there.
    fn back(area: &mut Settings) -> Step {
        let Screen::Plain(plain) = &area.screen else { return Step::Leave };
        let row = match plain {
            Plain::List(_) => return Step::Leave,
            Plain::Restarts => return Change::Stay.into(),
            Plain::Length(_) | Plain::Code(_) | Plain::Saved | Plain::Removed => Row::Passcode,
            Plain::Card => Row::Card,
            Plain::Recovery(_) | Plain::NotRestarted => Row::Recovery,
        };
        Self::go(area, Plain::List(row), Change::Returned)
    }

    fn touch_row(area: &mut Settings, row: Row, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        let has_bluetooth = around.has(CONNECTION);
        let seen = Seen::new(around.settings(), has_bluetooth, around.card());
        let (at, row) = seen.find(row);
        area.screen = Screen::Plain(Plain::List(row));
        let is_press = matches!(touch, Touch::Press(_));
        let steps = match touch.key() {
            _ if is_ok => 1,
            Some(Key::Left) if matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => -1,
            Some(Key::Right) if matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => 1,
            _ => 0,
        };
        if steps != 0 {
            let (Has::Setting(place) | Has::Choice(place, _)) = &row.line().has else {
                return if is_ok { Self::use_row(area, row, around) } else { Change::Moved.into() };
            };
            // A key that stays down goes on with a number, and turns all else only once.
            let goes = match place.kind::<Device>() {
                Kind::Number { .. } => !is_ok,
                _ => is_ok || is_press,
            };
            let goes = goes && !row.is_idle(around.settings());
            if goes {
                place.step(around.change_device(), steps);
            }
            return if is_ok && !goes { Change::Stay.into() } else { Change::Moved.into() };
        }
        if matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            let next = step(at, seen.rows().count(), touch);
            area.screen = Screen::Plain(Plain::List(seen.rows().nth(next).unwrap_or(row)));
            return Change::Moved.into();
        }
        Change::Stay.into()
    }

    /// What OK does on a row that opens something, or does it.
    fn use_row(area: &mut Settings, row: Row, around: &mut Around<'_, '_>) -> Step {
        let opens = match row {
            Row::Passcode if around.settings().code.is_some() => Plain::Code(Asking::current(After::New)),
            Row::Passcode => Plain::Length(FIRST_LENGTH),
            Row::RemovePasscode => Plain::Code(Asking::current(After::Remove)),
            Row::Recovery => Plain::Recovery(Scroll::default()),
            Row::Card => Plain::Card,
            Row::TurnOff => {
                around.asks(Wish::TurnOff);
                return Change::Moved.into();
            }
            Row::All => return area.show_next(Screen::List(Page::Index, Item::Open(Page::Display))),
            _ => return Change::Stay.into(),
        };
        Self::go(area, opens, Change::Opened)
    }

    fn show_rows(row: Row, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let settings = sight.settings;
        let seen = Seen::new(settings, sight.has(CONNECTION), sight.card());
        let (selected, _) = seen.find(row);
        let list = |at: usize, show: &mut dyn FnMut(Shows<'_>)| {
            sight.lend(|sight| {
                let Some(row) = seen.rows().nth(at) else { return };
                let line = row.line();
                // Held upright, only the selected one has room for all of its name.
                let is_short = at != selected && settings.turn == Turn::Portrait;
                let say = |words: Always| sight.say(words);
                let (words, none, off) = if is_short { (line.short, NO, OFF_SHORT) } else { (line.name, NONE, OFF) };
                let words = say(words);
                let text;
                let (does, detail) = match &line.has {
                    _ if row.is_idle(settings) => return show(Shows::fact(words, say(PIN_IN_USE))),
                    Has::TurnsOff => return show(Shows::of(Action::hold(words))),
                    Has::Choice(place, all) => {
                        let now = all.get(place.number(settings) as usize).copied().unwrap_or(Both("", ""));
                        (Some(CHANGE), Detail::Choice(sight.say(now).into()))
                    }
                    Has::Setting(place) => match (place.kind::<Device>(), place.number(settings)) {
                        (Kind::Switch, number) => (Some(CHANGE), Detail::Switch(number != 0)),
                        (_, number) => {
                            text = if number == 0 { Short::of(say(off)) } else { percent(number) };
                            (None, Detail::Choice(text.as_str().into()))
                        }
                    },
                    Has::Opens => match row {
                        Row::Passcode if seen.has_code => (Some(CHANGE), Detail::More),
                        Row::Passcode | Row::Card => (Some(OPEN), Detail::Text(say(none).into())),
                        Row::All => (Some(OPEN), Detail::More),
                        _ => (Some(OPEN), Detail::None),
                    },
                };
                let row = match does {
                    Some(does) => Shows::new(words, Action::press(say(does))),
                    None => Shows::fact(words, ""),
                };
                show(row.detail(detail));
            });
        };
        let list = List { count: seen.rows().count(), selected, row: &list, empty: None };
        to.plain("plain", sight.say(SETTINGS), &Content::List(list));
    }
}

const LENGTHS: usize = Code::LONGEST - Code::SHORTEST + 1;
/// The place of six keys.
const FIRST_LENGTH: usize = 6 - Code::SHORTEST;

fn show_lengths(selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let row = |at: usize, show: &mut dyn FnMut(Shows<'_>)| {
        let count = short!("{}", at + Code::SHORTEST);
        sight.lend(|sight| {
            let detail = if at == 0 { Detail::Text(sight.say(WEAK).into()) } else { Detail::None };
            show(Shows::new(Name(count.as_str()), Action::press(sight.say(NEXT))).detail(detail));
        });
    };
    let list = List { count: LENGTHS, selected, row: &row, empty: None };
    to.plain("lock.passcode.length", sight.say(HOW_MANY_KEYS), &Content::List(list));
}

impl Door<Settings> for Small {
    /// Back from the other pages, whose code does not come.
    fn retreat(&self, area: &mut Settings, _: &mut Around<'_, '_>) -> bool {
        area.go(Screen::Plain(Plain::List(Row::All)));
        true
    }

    fn open(&self, area: &mut Settings, to: To<'_>, _: &mut Around<'_, '_>) -> Option<()> {
        let To::Screen(At { entry, .. }) = to else { return None };
        let (_, row) = ENTRIES.into_iter().find(|(name, _)| *name == entry)?;
        area.screen = Screen::Plain(Plain::List(row));
        Some(())
    }

    fn nature(&self, area: &Settings) -> Nature {
        let Screen::Plain(plain) = &area.screen else { return Nature::STILL };
        let (says, end) = match plain {
            Plain::Saved => (Says::Signal(Signal::Done), None),
            Plain::Removed => (Says::Signal(Signal::Done), Some(End::Screen(1_500))),
            Plain::Restarts => (Says::Critical, None),
            Plain::NotRestarted => (Says::Signal(Signal::Failed), None),
            _ => (Says::Nothing, None),
        };
        // Each of these lets a program do more than the person let it.
        let is_only_for_person = matches!(
            plain,
            Plain::List(Row::Passcode | Row::RemovePasscode) | Plain::Length(_) | Plain::Code(_) | Plain::Saved
        );
        Nature { says, end, is_awaited: matches!(plain, Plain::Restarts), is_only_for_person, ..Nature::STILL }
    }

    fn show(&self, area: &Settings, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let Screen::Plain(plain) = &area.screen else { return };
        let note = match plain {
            Plain::List(row) => return Self::show_rows(*row, to, sight),
            Plain::Length(selected) => return show_lengths(*selected, to, sight),
            Plain::Code(asking) => return asking.show(to, sight),
            Plain::Recovery(scroll) => return restart::show_recovery(scroll, to, sight),
            Plain::Restarts => return restart::show_restarting(to, sight),
            Plain::NotRestarted => return restart::show_failed(Start::OwnRecovery, to, sight),
            Plain::Saved => &IS_SAVED,
            Plain::Removed => &IS_REMOVED,
            Plain::Card => &CARD_MESSAGE,
        };
        note.show(&Now::default(), to);
    }

    fn touch(&self, area: &mut Settings, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        if touch == Touch::Press(Key::Back) {
            return Self::back(area);
        }
        let now = around.now;
        let Screen::Plain(plain) = &mut area.screen else { return Change::Stay.into() };
        match plain {
            Plain::List(row) => {
                let row = *row;
                Self::touch_row(area, row, touch, is_ok, around)
            }
            Plain::Length(selected) => {
                if is_ok {
                    let asking = Asking::chosen(*selected + Code::SHORTEST);
                    return Self::go(area, Plain::Code(asking), Change::Opened);
                }
                if let Touch::Press(_) | Touch::Repeat(_) = touch {
                    *selected = leap(*selected, LENGTHS, touch);
                }
                Change::Moved.into()
            }
            Plain::Code(asking) => match asking.touch(touch, around.change_device(), now) {
                Given::Going => Change::Moved.into(),
                Given::Right(After::New) => Self::go(area, Plain::Length(FIRST_LENGTH), Change::Opened),
                Given::Right(After::Remove) => {
                    around.change_device().code = None;
                    Self::go(area, Plain::Removed, Change::Opened)
                }
                Given::Saved => Self::go(area, Plain::Saved, Change::Opened),
            },
            Plain::Recovery(_) if is_ok => {
                let step = Self::go(area, Plain::Restarts, Change::Opened);
                area.doing = Some(Work::Restart(Start::OwnRecovery));
                step
            }
            Plain::Recovery(scroll) => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            Plain::Saved if is_ok => Self::back(area),
            Plain::Saved | Plain::Removed | Plain::Card | Plain::Restarts | Plain::NotRestarted => Change::Stay.into(),
        }
    }

    fn end(&self, area: &mut Settings, _: &mut Around<'_, '_>) -> Step {
        if let Screen::Plain(Plain::Removed) = area.screen { Self::back(area) } else { Change::Stay.into() }
    }

    /// It never began.
    fn stop(&self, area: &mut Settings, _: &mut Around<'_, '_>) -> Step {
        area.doing = None;
        if let Screen::Plain(Plain::Restarts) = area.screen {
            return Self::go(area, Plain::List(Row::Recovery), Change::Returned);
        }
        Change::Stay.into()
    }

    fn work(&self, area: &Settings) -> Option<Work> {
        area.doing
    }

    fn heard(&self, area: &mut Settings, _: &Work, told: Told<Found>, _: &mut Around<'_, '_>) -> Step {
        let Told::Over(ending) = told else { return Change::Stay.into() };
        area.doing = None;
        // When it is done the device is about to start again, and this is the last thing that it shows.
        if ending == Ending::Done { Change::Stay.into() } else { Self::go(area, Plain::NotRestarted, Change::Opened) }
    }

    fn returned(&self, area: &mut Settings, _: Returned<'_>, _: &mut Around<'_, '_>) -> Step {
        area.doing = None;
        Change::Returned.into()
    }

    /// Other rows are there now.
    fn sd_card(&self, _: &mut Settings, _: SdCard, _: &mut Around<'_, '_>) -> Step {
        Change::Keys.into()
    }

    fn is_unsaved(&self, _: &Settings) -> bool {
        false
    }

    fn fold(&self, area: &Settings) -> Option<Spot> {
        matches!(area.screen, Screen::Plain(Plain::List(_))).then(|| Spot::new("settings"))
    }
}

/// Each screen of its own. Those of the passcode and of the recovery look as they do on the large pages.
pub(crate) fn scenes(give: &mut dyn FnMut(&'static str, Settings)) {
    let mut scene = |words, plain| give(words, Settings::new(Screen::Plain(plain)));
    scene("", Plain::List(Row::Light));
    scene("lock", Plain::List(Row::LockAfter));
    scene("recovery", Plain::List(Row::Recovery));
    scene("", Plain::Card);
}
