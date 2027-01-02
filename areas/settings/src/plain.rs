// SPDX-License-Identifier: GPL-3.0-only

//! What there is of the settings without a card: one page, in the firmware, because the others come from the card. It has
//! what a person cannot do without, in the order of the large pages, and it says what the card is for.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, List, Name, Row as Shows, Scroll, Signal, Touch, Turn, View, leap, step,
};
use oxiflipper_ports::machine::Start;
use oxiflipper_ui::{
    At, Change, Choice as _, Code, Door, End, Ending, Nature, Note, Now, Returned, Says, SdCard, Shown, Sight, Sign,
    Spot, Stays, Step, To, Told, Wish, options::NoOptions,
};

use crate::{
    Around, Found, Page, Screen, Settings,
    always::*,
    passcode::{After, Asking, Given, IS_REMOVED, IS_SAVED},
    restart,
    rows::Item,
    say::short,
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

impl Row {
    /// Its name, the same where that has no room, and what OK does.
    const fn says(self) -> (Always, Always, Option<Always>) {
        match self {
            Self::Light => (DISPLAY_LIGHT, LIGHT, None),
            Self::Sound => (SOUND, SOUND, Some(CHANGE)),
            Self::Volume => (VOLUME, VOLUME, None),
            Self::Vibration => (VIBRATION, VIBRATION, Some(CHANGE)),
            Self::LockAfter => (LOCK_AFTER, AFTER, Some(CHANGE)),
            Self::Passcode => (PASSCODE, PASSCODE, Some(OPEN)),
            Self::RemovePasscode => (REMOVE_PASSCODE, REMOVE_SHORT, Some(OPEN)),
            Self::TurnOff => (TURN_OFF, TURN_OFF, None),
            Self::Bluetooth => (BLUETOOTH, BLUETOOTH, Some(CHANGE)),
            Self::Card => (CARD, CARD_SHORT, Some(OPEN)),
            Self::Language => (LANGUAGE, LANGUAGE, Some(CHANGE)),
            Self::Recovery => (RECOVERY, RECOVERY_SHORT, Some(OPEN)),
            Self::All => (ALL_SETTINGS, ALL_SHORT, Some(OPEN)),
        }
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
    fn new(settings: &oxiflipper_ui::Settings, has_bluetooth: bool, card: Option<SdCard>) -> Self {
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
        let settings = around.change_device();
        if steps != 0 {
            // A key that stays down goes on with a number, and turns all else only once.
            let is_once = is_ok || is_press;
            match row {
                Row::Light if !is_ok => settings.display.light = settings.display.light.step(steps),
                Row::Volume if !is_ok => settings.speaker.volume = settings.speaker.volume.step(steps),
                Row::Sound if is_once => settings.sound = settings.sound.map(|is_on| !is_on),
                Row::Vibration if is_once && !settings.look.has_color => settings.vibration.on ^= true,
                Row::Bluetooth if is_once => settings.connection.bluetooth ^= true,
                Row::LockAfter if is_once => settings.lock.after = other(settings.lock.after, steps),
                Row::Language if is_once => settings.language = other(settings.language, steps),
                _ if is_ok => return Self::use_row(area, row, around),
                _ => {}
            }
            return Change::Moved.into();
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
            let Some(row) = seen.rows().nth(at) else { return };
            let (whole, short, mut does) = row.says();
            // Held upright, only the selected one has room for all of its name.
            let is_short = at != selected && settings.turn == Turn::Portrait;
            let say = |words: Always| sight.say(words);
            let (words, none) = if is_short { (short, NO) } else { (whole, NONE) };
            let text;
            let detail = match row {
                Row::Light | Row::Volume => {
                    let number = if row == Row::Light { &settings.display.light } else { &settings.speaker.volume };
                    text = match number.get() {
                        0 => short!("{}", say(if is_short { OFF_SHORT } else { OFF })),
                        number => short!("{number}%"),
                    };
                    Detail::Choice(text.as_str().into())
                }
                Row::Sound => Detail::Switch(settings.sound == Some(true)),
                Row::Vibration if settings.look.has_color => return show(Shows::fact(say(words), say(PIN_IN_USE))),
                Row::Vibration => Detail::Switch(settings.vibration.on),
                Row::Bluetooth => Detail::Switch(settings.connection.bluetooth),
                Row::LockAfter => Detail::Choice(sight.say(settings.lock.after.words()).into()),
                Row::Language => Detail::Choice(settings.language.name().into()),
                Row::Passcode if !seen.has_code => Detail::Text(say(none).into()),
                Row::Card => Detail::Text(say(none).into()),
                Row::Passcode => {
                    does = Some(CHANGE);
                    Detail::More
                }
                Row::All => Detail::More,
                Row::RemovePasscode | Row::Recovery => Detail::None,
                Row::TurnOff => return show(Shows::of(Action::hold(say(words)))),
            };
            let row = match does {
                Some(does) => Shows::new(say(words), Action::press(say(does))),
                None => Shows::fact(say(words), ""),
            };
            show(row.detail(detail));
        };
        let list = List { count: seen.rows().count(), selected, row: &list, empty: None };
        to.view("plain", &View::new(sight.say(SETTINGS), Content::List(list)));
    }
}

/// The one that comes so many after this one. It goes round.
fn other<C: oxiflipper_ui::Choice>(now: C, steps: i32) -> C {
    let count = C::ALL.len() as i32;
    C::ALL.get((now.place() as i32 + steps).rem_euclid(count) as usize).copied().unwrap_or(now)
}

const LENGTHS: usize = Code::LONGEST - Code::SHORTEST + 1;
/// The place of six keys.
const FIRST_LENGTH: usize = 6 - Code::SHORTEST;

fn show_lengths(selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let row = |at: usize, show: &mut dyn FnMut(Shows<'_>)| {
        let count = short!("{}", at + Code::SHORTEST);
        let detail = if at == 0 { Detail::Text(sight.say(WEAK).into()) } else { Detail::None };
        show(Shows::new(Name(count.as_str()), Action::press(sight.say(NEXT))).detail(detail));
    };
    let list = List { count: LENGTHS, selected, row: &row, empty: None };
    to.view("lock.passcode.length", &View::new(sight.say(HOW_MANY_KEYS), Content::List(list)));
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
        note.show(&Now::default(), to, sight.language());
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
