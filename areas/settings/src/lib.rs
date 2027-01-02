// SPDX-License-Identifier: GPL-3.0-only

//! How the device works, and what it is. What only one area needs is a setting of that area.
//!
//! What a page changes is in the settings of the device, and whoever goes by them looks there. What a page only shows,
//! such as the battery, comes from a [`Work`] that goes on while the page is on.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Alphabet, Dial, Icon, Key, Keyboard, Scroll, Signal, Text, Touch, Typing, leap, step};
use oxiflipper_ports::machine::{CardIs, Facts, Power, Speeds, Start, Trouble};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    Area, At, Card, CardProblem, Change, Code, Door, End, Ending, Entry, Language, Lead, Nature, NoOptions, Posed, Returned,
    Route, Says, SdCard, Settings as Device, Shown, Sight, Spot, Stays, Step, To, Told, Whole, Wish, Words,
    settings::{Alarm, Alarms, DateOrder, Days, OwnName},
};

mod agent;
mod always;
mod answers;
mod asked;
mod counter;
mod facts;
mod guests;
mod news;
mod passcode;
mod plain;
mod restart;
mod ringer;
mod rows;
mod say;
mod show;
mod unkept;
mod words;
mod work;

pub use guests::{ASKS, Asks as CardAsks, UNREADABLE, not_saved, wiped};

use agent::Wanted;
pub use answers::answer;
pub use counter::{Answer, Answers, Counter, answer_at_once, is_for_counter};
use facts::{FACTS, OnlyTells};
pub use guests::question;
pub use news::{Changed, News};
use passcode::{After, Asking, Given};
use plain::{PLAIN, Plain, Small};
pub use ringer::Ringer;
use rows::{Item, Named, Page, Seen};
use say::short;
pub use unkept::UNKEPT;
use words::*;
pub use work::{Found, Topic, Work, look, restart, run};

type Around<'a, 'b> = oxiflipper_ui::Around<'a, 'b, NoOptions>;

#[derive(Stays)]
pub struct Settings {
    screen: Screen,
    known: Known,
    /// As the display has them. A program changes those of the device too, and one that rings may turn itself off, so
    /// [`Settings::follow_alarms`] comes before anything is done with them.
    alarms: Alarms,
    /// The one that is open.
    alarm: usize,
    /// The day that the person chose. A short month has another one only for as long as it is there.
    day: Option<u8>,
    /// What a key began. Without it the page looks at what it shows.
    doing: Option<Work>,
    /// Nobody goes on telling the page what it shows.
    rests: bool,
    /// Why the last work did not get to its end.
    trouble: Option<Trouble>,
    /// The card went while this screen was there.
    is_gone: bool,
    note: Option<Words>,
    /// Where the person came from elsewhere, and goes back from.
    entered: Option<Text<24>>,
    /// What a program asked for, when one did.
    wanted: Option<Wanted>,
}

/// What the works found so far.
#[derive(Default, Stays)]
struct Known {
    now: Option<Stamp>,
    /// The gauge may give no answer.
    power: Option<Option<Power>>,
    card: Option<CardIs>,
    facts: Option<Facts>,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard in")]
#[derive(Stays)]
enum Screen {
    /// Without a card, and only in the part that stays.
    Plain(Plain),
    List(Page, Item),
    Time {
        dial: Dial,
        /// What it said at first, when that is no reason to set it: OK only leaves.
        began: Option<Alarm>,
        what: What,
    },
    Points(Dial),
    Typing(Keyboard),
    Battery(Scroll),
    Card(Scroll),
    /// The version, and all that is known of the device once the person goes on.
    About(Option<Scroll>),
    /// The person may take the card out.
    Out,
    /// How far it is, once it measures.
    Speed(Option<u8>),
    Speeds(Speeds, Scroll),
    Asks(Asks, usize),
    /// No key does anything until it is over.
    Goes(Does, u8),
    /// The card was formatted.
    Ready {
        /// What this version keeps on a card went with the rest, and can be put back.
        puts_back: bool,
    },
    Trouble(Does, Trouble),
    /// What comes, before the display goes dark.
    Recovery(Scroll),
    /// What a passcode is.
    Guide,
    /// What it is good for, and what it is not.
    Rules(Scroll),
    Code(Asking),
    Saved,
    Removed,
}

/// Whose time a dial has.
#[derive(Clone, Copy, Stays)]
enum What {
    Clock,
    /// The one that is open.
    Alarm,
    NewAlarm,
}

/// What is asked before it is done.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Asks {
    DeleteAlarm,
    Format,
    Reset,
    Wipe,
    Usb,
    Bluetooth,
    EraseAfterTen,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Does {
    /// It lets go of the card, or takes it back.
    Card,
    Measure,
    Format,
    Restart(Start),
    Reset,
    Wipe,
}

/// Why a screen about the card has nothing to show.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lack {
    Missing,
    Gone,
    NotRead,
    Released { is_power_needed: bool },
}

/// Back from these goes to where the person came from. From any other page it goes up in Settings.
const LEAVES: [&str; 12] = [
    "about",
    "battery.details",
    "battery.off",
    "card",
    "card.details",
    "card.format",
    "card.speed",
    "clock.first",
    "dolphin",
    "line",
    "reset",
    "wipe",
];
/// Said with a [`Spot`] for one of these, when the person came to it from inside Settings.
const FROM_INSIDE: &str = "inside";
/// Screens of other areas that keys lead to from here.
const REPAIR: &str = "update.repair";
const INTRO: &str = "mine.start.greeting";

/// The longest name that phones and USB take.
const NAME_LENGTH: usize = 8;
const YEARS: core::ops::RangeInclusive<u16> = 2000..=2099;

impl Default for Settings {
    fn default() -> Self {
        Self::new(Screen::About(None))
    }
}

impl Settings {
    fn new(screen: Screen) -> Self {
        Self {
            screen,
            known: Known::default(),
            alarms: Alarms::default(),
            alarm: 0,
            day: None,
            doing: None,
            rests: false,
            trouble: None,
            is_gone: false,
            note: None,
            entered: None,
            wanted: None,
        }
    }

    fn go(&mut self, screen: Screen) {
        (self.screen, self.doing, self.note) = (screen, None, None);
        (self.rests, self.is_gone) = (false, false);
    }

    fn show_next(&mut self, screen: Screen) -> Step {
        self.go(screen);
        Change::Opened.into()
    }

    /// Somebody opened the screen that is on by its name.
    fn enter(&mut self, about: &str, settings: &Device) {
        self.alarms = settings.alarms;
        let place = self.place();
        self.entered = (LEAVES.contains(&place) && about != FROM_INSIDE).then(|| Text::of(place));
    }

    fn open_page(&mut self, page: Page, settings: &Device) -> Step {
        self.show_next(Screen::List(page, page.first(settings)))
    }

    fn begin(&mut self, screen: Screen, work: Work) -> Step {
        self.go(screen);
        self.doing = Some(work);
        Change::Opened.into()
    }

    fn restart(&mut self, start: Start) -> Step {
        self.begin(Screen::Goes(Does::Restart(start), 0), Work::Restart(start))
    }

    /// Which of the places that open by name this is a part of.
    const fn place(&self) -> &'static str {
        match &self.screen {
            Screen::List(page, _) => page.name(),
            Screen::Battery(_) => "battery.details",
            Screen::Card(_) => "card.details",
            Screen::About(_) => "about",
            Screen::Speed(_) | Screen::Speeds(..) | Screen::Trouble(Does::Measure, _) => "card.speed",
            Screen::Asks(Asks::Format, _)
            | Screen::Goes(Does::Format, _)
            | Screen::Ready { .. }
            | Screen::Trouble(Does::Format, _) => "card.format",
            Screen::Asks(Asks::Reset, _) | Screen::Trouble(Does::Reset, _) => "reset",
            Screen::Asks(Asks::Wipe, _) | Screen::Trouble(Does::Wipe, _) => "wipe",
            _ => "",
        }
    }

    /// Where Back goes, if that is in Settings.
    fn parent(&self, settings: &Device) -> Option<(Page, Item)> {
        let entered = self.entered.as_ref().map(Text::as_str);
        if entered == Some(self.place()) {
            return None;
        }
        let clock = if entered == Some(Page::FirstClock.name()) { Page::FirstClock } else { Page::Clock };
        let lock = (Page::Lock, Item::Passcode);
        Some(match &self.screen {
            Screen::Plain(_) => return None,
            Screen::List(page, _) => match page {
                // These two are a part of how the device looks, and are opened from there.
                Page::Index | Page::Line | Page::Dolphin => return None,
                Page::Date => (clock, Item::Date),
                Page::Alarms => (Page::Clock, Item::Open(Page::Alarms)),
                Page::Alarm => (Page::Alarms, Item::Alarm(self.alarm as u8)),
                Page::Days => (Page::Alarm, Item::Repeats),
                Page::LockShows => (Page::Lock, Item::Open(Page::LockShows)),
                Page::Passcode => lock,
                Page::Length if settings.code.is_some() => (Page::Passcode, Item::NewPasscode),
                Page::Length => lock,
                Page::Name => (Page::Advanced, Item::Open(Page::Name)),
                Page::Off => (Page::Index, Item::Open(Page::Battery)),
                Page::FirstClock => (Page::Index, Item::Open(Page::Clock)),
                page => (Page::Index, Item::Open(*page)),
            },
            Screen::Time { what: What::Clock, .. } => (clock, Item::Time),
            Screen::Time { what: What::NewAlarm, .. } => (Page::Alarms, Item::NewAlarm),
            Screen::Time { what: What::Alarm, .. } => (Page::Alarm, Item::AlarmTime),
            Screen::Points(_) => (Page::Dolphin, Item::Points),
            Screen::Typing(_) => (Page::Name, Item::TypeName),
            Screen::Battery(_) => (Page::Battery, Item::Charge),
            Screen::Card(_) | Screen::Ready { .. } => (Page::Card, Item::FreeSpace),
            Screen::About(_) => (Page::Index, Item::About),
            Screen::Out => (Page::Card, Item::UseCard),
            Screen::Trouble(Does::Card, _) => (Page::Card, Item::TakeOut),
            Screen::Speed(_) | Screen::Speeds(..) | Screen::Trouble(Does::Measure, _) => (Page::Card, Item::Speed),
            Screen::Asks(Asks::Format, _) | Screen::Trouble(Does::Format, _) => (Page::Card, Item::Format),
            Screen::Trouble(Does::Restart(Start::Again), _) => (Page::Battery, Item::Restart),
            Screen::Trouble(Does::Restart(_), _) | Screen::Recovery(_) => (Page::Advanced, Item::Recovery),
            Screen::Asks(Asks::Reset, _) | Screen::Trouble(Does::Reset, _) => (Page::Advanced, Item::Reset),
            Screen::Asks(Asks::Wipe, _) | Screen::Trouble(Does::Wipe, _) => (Page::Advanced, Item::Wipe),
            Screen::Asks(Asks::DeleteAlarm, _) => (Page::Alarm, Item::DeleteAlarm),
            Screen::Asks(Asks::Usb, _) => (Page::Lock, Item::Person(Named::LockUsb)),
            Screen::Asks(Asks::Bluetooth, _) => (Page::Lock, Item::Person(Named::LockBluetooth)),
            Screen::Asks(Asks::EraseAfterTen, _) => (Page::Lock, Item::Person(Named::LockEraseAfterTen)),
            Screen::Guide | Screen::Rules(_) | Screen::Saved | Screen::Removed => lock,
            Screen::Code(asking) => match asking.after() {
                Some(After::New) => (Page::Passcode, Item::NewPasscode),
                Some(After::Remove) => (Page::Passcode, Item::RemovePasscode),
                None => (Page::Length, Item::Steps(asking.length(settings) as u8)),
            },
            // No key gets here.
            Screen::Goes(..) => (Page::Index, Item::Open(Page::Advanced)),
        })
    }

    fn back(&mut self, settings: &Device) -> Step {
        if let Screen::Rules(_) = self.screen {
            self.go(Screen::Guide);
            return Change::Returned.into();
        }
        let Some((page, item)) = self.parent(settings) else { return Step::Leave };
        self.go(Screen::List(page, item));
        Change::Returned.into()
    }

    fn lack(&self) -> Option<Lack> {
        match (&self.screen, self.known.card.as_ref()?) {
            (Screen::Card(_) | Screen::Speed(None) | Screen::Asks(Asks::Format, _), card) => match card {
                CardIs::None if self.is_gone => Some(Lack::Gone),
                CardIs::None => Some(Lack::Missing),
                CardIs::NotRead if !matches!(self.screen, Screen::Asks(..)) => Some(Lack::NotRead),
                &CardIs::Released { is_power_needed } => Some(Lack::Released { is_power_needed }),
                CardIs::NotRead | CardIs::Starting | CardIs::InUse(_) => None,
            },
            (Screen::Out, CardIs::NotRead) => Some(Lack::NotRead),
            _ => None,
        }
    }

    /// Takes the alarms as they are now, and finds the one that is open among them by its time and its days. When it is not
    /// there any more, whatever was about it gives way to the list. Then this says yes.
    fn follow_alarms(&mut self, settings: &Device) -> bool {
        let before = core::mem::replace(&mut self.alarms, settings.alarms);
        let is_about_it = matches!(
            self.screen,
            Screen::List(Page::Alarm | Page::Days, _)
                | Screen::Asks(Asks::DeleteAlarm, _)
                | Screen::Time { what: What::Alarm, .. }
        );
        let Some(open) = before.get(self.alarm).filter(|_| is_about_it) else { return false };
        let of = |alarm: Alarm| (alarm.hour(), alarm.minute(), alarm.days);
        if self.alarms.get(self.alarm).is_some_and(|alarm| of(alarm) == of(open)) {
            return false;
        }
        if let Some(at) = self.alarms.iter().position(|alarm| of(alarm) == of(open)) {
            self.alarm = at;
            return false;
        }
        self.go_to_alarms();
        true
    }

    /// The list, on the one that took the place of the one that was open, or on the last one.
    fn go_to_alarms(&mut self) {
        let at = self.alarm.min(self.alarms.count().saturating_sub(1));
        self.go(Screen::List(Page::Alarms, Item::Alarm(at as u8)));
    }

    /// Changes the alarm that is open.
    fn change_alarm(&mut self, settings: &mut Device, change: impl FnOnce(&mut Alarm)) -> Step {
        if self.follow_alarms(settings) {
            return Change::Returned.into();
        }
        if let Some(mut alarm) = settings.alarms.get(self.alarm) {
            change(&mut alarm);
            settings.alarms.put(Some(self.alarm), alarm);
            self.alarms = settings.alarms;
        }
        Change::Moved.into()
    }

    /// Goes so many days, months or years on.
    fn change_date(&mut self, item: Item, steps: i32) -> Step {
        let Some(now) = self.known.now else { return Change::Stay.into() };
        let around = |now: u16, least: u16, most: u16| {
            let count = i32::from(most - least) + 1;
            least + (i32::from(now) - i32::from(least) + steps).rem_euclid(count) as u16
        };
        let (mut year, mut month, mut day) = (now.year, now.month, self.day.unwrap_or(now.day));
        match item {
            Item::Year => year = around(year.clamp(*YEARS.start(), *YEARS.end()), *YEARS.start(), *YEARS.end()),
            Item::Month => month = around(month.into(), 1, 12) as u8,
            _ => day = around(now.day.into(), 1, say::days_in(year, month).into()) as u8,
        }
        self.day = Some(day);
        let day = day.min(say::days_in(year, month));
        self.known.now = Some(Stamp { year, month, day, ..now });
        self.doing = Some(Work::SetDate { year, month, day });
        Change::Moved.into()
    }

    fn turn_favorite(&mut self, page: Page, around: &mut Around<'_, '_>) -> Step {
        let target = page.target();
        let favorites = around.favorites();
        let done = match favorites.row(&target) {
            Some(_) => favorites.remove(&target).map(|_| ()),
            None => favorites.add(target, None).map(|_| ()),
        };
        self.note = done.err().map(|code| match code {
            ProblemCode::NoCard => const { CARD_MISSING.both() }.into(),
            ProblemCode::Full => const { NO_ROOM.both() }.into(),
            _ => const { FAILED.both() }.into(),
        });
        Change::Moved.into()
    }

    /// What OK, Left and Right do on a row. There is none where they do nothing.
    fn act(&mut self, page: Page, item: Item, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Option<Step> {
        let (steps, repeats) = match touch {
            _ if is_ok => (1, false),
            Touch::Press(Key::Left) => (-1, false),
            Touch::Press(Key::Right) => (1, false),
            Touch::Repeat(Key::Left) => (-1, true),
            Touch::Repeat(Key::Right) => (1, true),
            _ => return None,
        };
        let moved = Some(Change::Moved.into());
        let settings = around.change_device();
        // What goes on for as long as an arrow is down.
        match item {
            Item::Set(name) if rows::is_idle(settings, name.name()) => return None,
            Item::Set(name) if rows::is_number(settings, name.name()) => {
                rows::change(settings, name.name(), steps);
                return moved;
            }
            Item::Anger if settings.dolphin.always_happy => return None,
            Item::Anger => {
                rows::change_anger(&mut around.home().dolphin, steps);
                return moved;
            }
            Item::Level => {
                rows::change_level(&mut around.home().dolphin, steps);
                return moved;
            }
            _ => {}
        }
        // A key that stays down turns a switch only once.
        let is_changed = !repeats;
        let is_row_that_changes = matches!(
            item,
            Item::Set(_)
                | Item::Person(_)
                | Item::NewNames
                | Item::Favorite
                | Item::AlarmOn
                | Item::On(_)
                | Item::Day
                | Item::Month
                | Item::Year
        ) || item == Item::Repeats && !is_ok;
        if is_row_that_changes {
            if !is_changed {
                return Some(Change::Stay.into());
            }
            return Some(match item {
                // It goes with the hand that holds the device, which the shell knows.
                Item::Set(Named::DeviceGrip) => {
                    settings.turn_with(if steps < 0 { Key::Left } else { Key::Ok });
                    Change::Moved.into()
                }
                Item::Person(Named::LockUsb) if !settings.lock.usb => self.show_next(Screen::Asks(Asks::Usb, 0)),
                Item::Person(Named::LockBluetooth) if !settings.lock.bluetooth => {
                    self.show_next(Screen::Asks(Asks::Bluetooth, 0))
                }
                Item::Person(Named::LockEraseAfterTen) if !settings.lock.erase_after_ten => {
                    self.show_next(Screen::Asks(Asks::EraseAfterTen, 0))
                }
                Item::Set(name) | Item::Person(name) => {
                    rows::change(settings, name.name(), steps);
                    Change::Moved.into()
                }
                Item::NewNames => {
                    rows::change_new_names(settings, steps);
                    Change::Moved.into()
                }
                Item::AlarmOn => self.change_alarm(settings, |alarm| *alarm = alarm.turned()),
                Item::On(day) => self.change_alarm(settings, |alarm| alarm.days = alarm.days.turned(day.into())),
                Item::Repeats => {
                    const ALL: [Days; 4] = [Days::NONE, Days::EVERY, Days::WEEK, Days::WEEKEND];
                    self.change_alarm(settings, |alarm| {
                        let now = ALL.iter().position(|days| *days == alarm.days).unwrap_or(0) as i32;
                        let next = (now + steps).rem_euclid(ALL.len() as i32) as usize;
                        alarm.days = ALL[next];
                    })
                }
                Item::Favorite => self.turn_favorite(page, around),
                _ => self.change_date(item, steps),
            });
        }
        is_ok.then(|| self.use_row(item, around))
    }

    /// What OK does on a row that opens something, or does it.
    fn use_row(&mut self, item: Item, around: &mut Around<'_, '_>) -> Step {
        let top = Scroll::default;
        match item {
            Item::Open(page) => return self.open_page(page, around.settings()),
            Item::Area(area) => return Step::Go(Route::to(area.name())),
            Item::About => return self.show_next(Screen::About(None)),
            Item::Language(language) => {
                around.change_device().language = language;
                return self.back(around.settings());
            }
            Item::Save => return Step::Leave,
            Item::Time => {
                let began = self.known.now.and_then(|now| Alarm::at(now.hour, now.minute));
                let at = began.unwrap_or(Alarm::FIRST);
                let dial = show::dial(at.hour(), at.minute(), around.settings());
                return self.show_next(Screen::Time { dial, began, what: What::Clock });
            }
            Item::Date => {
                self.day = None;
                return self.open_page(Page::Date, around.settings());
            }
            Item::Alarm(at) => {
                self.alarm = at.into();
                return self.open_page(Page::Alarm, around.settings());
            }
            Item::NewAlarm | Item::AlarmTime => {
                let what = if item == Item::AlarmTime { What::Alarm } else { What::NewAlarm };
                let open = self.alarms.get(self.alarm).filter(|_| item == Item::AlarmTime);
                let alarm = open.unwrap_or(Alarm::FIRST);
                let dial = show::dial(alarm.hour(), alarm.minute(), around.settings());
                return self.show_next(Screen::Time { dial, began: None, what });
            }
            Item::Repeats => return self.open_page(Page::Days, around.settings()),
            Item::DeleteAlarm => return self.show_next(Screen::Asks(Asks::DeleteAlarm, 0)),
            Item::Charge => return self.show_next(Screen::Battery(top())),
            Item::Restart => return self.restart(Start::Again),
            Item::Recovery => return self.show_next(Screen::Recovery(top())),
            Item::TurnOff => around.asks(Wish::TurnOff),
            Item::LockKeys => around.asks(Wish::LockKeys),
            Item::LockAndTurnOff => around.asks(Wish::LockAndTurnOff),
            Item::FreeSpace => return self.show_next(Screen::Card(top())),
            // The page stays until it is done, which takes a moment only while a file is still open.
            Item::TakeOut => self.doing = Some(Work::Release),
            Item::UseCard => self.doing = Some(Work::TakeBack),
            Item::Speed => return self.begin(Screen::Speed(Some(0)), Work::Measure),
            Item::Format | Item::NotRead => return self.show_next(Screen::Asks(Asks::Format, 0)),
            Item::RealName => {
                around.change_device().identity.name = OwnName::default();
                around.change_device().identity.address = false;
            }
            Item::TypeName => {
                let name = Text::<NAME_LENGTH>::of(rows::name(around.settings(), &self.known));
                let empty = || Keyboard::new(Alphabet::Plain, NAME_LENGTH);
                return self.show_next(Screen::Typing(empty().with_text(name.as_str()).unwrap_or_else(empty)));
            }
            Item::Reset => return self.show_next(Screen::Asks(Asks::Reset, 0)),
            Item::Wipe => return self.show_next(Screen::Asks(Asks::Wipe, 0)),
            Item::Passcode if around.settings().code.is_some() => {
                return self.open_page(Page::Passcode, around.settings());
            }
            Item::Passcode => return self.show_next(Screen::Guide),
            Item::NewPasscode => {
                return self.show_next(Screen::Code(Asking::current(After::New)));
            }
            Item::RemovePasscode => {
                return self.show_next(Screen::Code(Asking::current(After::Remove)));
            }
            Item::Steps(length) => return self.show_next(Screen::Code(Asking::chosen(length.into()))),
            Item::Points => {
                let dial = Dial::new(short!("{:04}", around.home().dolphin.points()).as_str());
                return self.show_next(Screen::Points(dial));
            }
            Item::Set(_)
            | Item::Person(_)
            | Item::Favorite
            | Item::Day
            | Item::Month
            | Item::Year
            | Item::Weekday
            | Item::AlarmOn
            | Item::On(_)
            | Item::NoCard
            | Item::ReadingCard
            | Item::NewNames
            | Item::Level
            | Item::Anger => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    /// The person said yes.
    fn agree(&mut self, asks: Asks, around: &mut Around<'_, '_>) -> Step {
        let settings = around.change_device();
        match asks {
            Asks::DeleteAlarm => {
                if !self.follow_alarms(settings) {
                    settings.alarms.remove(self.alarm);
                    self.alarms = settings.alarms;
                    self.go_to_alarms();
                }
                Change::Returned.into()
            }
            Asks::Format => {
                let serial = match &self.known.card {
                    Some(CardIs::InUse(card)) => Some(card.serial),
                    _ => None,
                };
                self.begin(Screen::Goes(Does::Format, 0), Work::Format { serial })
            }
            Asks::Reset => self.begin(Screen::Goes(Does::Reset, 0), Work::Reset),
            Asks::Wipe => self.begin(Screen::Goes(Does::Wipe, 0), Work::Wipe),
            Asks::Usb | Asks::Bluetooth | Asks::EraseAfterTen => {
                match asks {
                    Asks::Usb => settings.lock.usb = true,
                    Asks::Bluetooth => settings.lock.bluetooth = true,
                    _ => settings.lock.erase_after_ten = true,
                }
                self.back(around.settings())
            }
        }
    }

    fn touch_list(&mut self, page: Page, item: Item, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        let (at, item, count) = {
            let has = |screen: &str| around.has(screen);
            let seen = Seen { settings: around.settings(), known: &self.known, alarms: &self.alarms, has: &has };
            let (at, item) = seen.find(page, item);
            (at, item, seen.rows(page).count())
        };
        self.screen = Screen::List(page, item);
        if let Some(step) = self.act(page, item, touch, is_ok, around) {
            return step;
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        let next = match page {
            Page::Index | Page::Alarms | Page::Length => leap(at, count, touch),
            _ => step(at, count, touch),
        };
        let has = |screen: &str| around.has(screen);
        let seen = Seen { settings: around.settings(), known: &self.known, alarms: &self.alarms, has: &has };
        self.screen = Screen::List(page, seen.rows(page).nth(next).unwrap_or(item));
        self.note = None;
        Change::Moved.into()
    }

    /// OK on a dial that says a time.
    fn set_time(&mut self, at: Alarm, what: What, settings: &mut Device) -> Step {
        match what {
            What::Clock => {
                let (hour, minute) = (at.hour(), at.minute());
                self.known.now = self.known.now.map(|now| Stamp { hour, minute, second: 0, ..now });
                let step = self.back(settings);
                self.doing = Some(Work::SetTime { hour, minute });
                step
            }
            What::Alarm => {
                if self.follow_alarms(settings) {
                    return Change::Returned.into();
                }
                self.change_alarm(settings, |alarm| *alarm = alarm.moved_to(at));
                self.back(settings)
            }
            What::NewAlarm => {
                let new = settings.alarms.put(None, Alarm::FIRST.moved_to(at));
                self.alarms = settings.alarms;
                let Some(new) = new else { return self.back(settings) };
                self.go(Screen::List(Page::Alarms, Item::Alarm(new as u8)));
                Change::Returned.into()
            }
        }
    }

    fn touch_screen(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        let is_step = matches!(touch, Touch::Press(_) | Touch::Repeat(_));
        let now = around.now;
        let (stay, top) = (Change::Stay.into(), Scroll::default());
        match &mut self.screen {
            Screen::List(..) | Screen::Plain(_) | Screen::Battery(_) | Screen::About(_) => stay,
            Screen::Time { dial, began, what } => {
                if let (true, Some(at)) = (is_ok, show::read(dial)) {
                    if *began == Some(at) {
                        return self.back(around.settings());
                    }
                    let what = *what;
                    return self.set_time(at, what, around.change_device());
                }
                let Some(key) = touch.key().filter(|_| is_step) else { return stay };
                dial.press(key);
                Change::Moved.into()
            }
            Screen::Points(dial) => {
                if is_ok {
                    let points = dial.text().parse().unwrap_or(0);
                    around.home().dolphin.set_points(points);
                    return self.back(around.settings());
                }
                let Some(key) = touch.key().filter(|_| is_step) else { return stay };
                dial.press(key);
                Change::Moved.into()
            }
            Screen::Typing(keyboard) => {
                let turn = around.settings().turn;
                match keyboard.touch(touch, is_ok, turn, around.now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(around.settings()),
                    Typing::Saved => {
                        let real = self.known.facts.as_ref().map(|facts| facts.name.as_str());
                        let name = Some(keyboard.text()).filter(|name| Some(*name) != real);
                        let name = name.and_then(OwnName::new).unwrap_or_default();
                        around.change_device().identity.name = name;
                        self.back(around.settings())
                    }
                }
            }
            Screen::Speeds(..) if is_ok => self.begin(Screen::Speed(Some(0)), Work::Measure),
            Screen::Ready { puts_back: true } if is_ok => Step::Go(Route::to(REPAIR)),
            Screen::Card(scroll) | Screen::Speeds(_, scroll) => {
                scroll.touch(touch);
                stay
            }
            Screen::Recovery(_) if is_ok => self.restart(Start::OwnRecovery),
            Screen::Recovery(scroll) => {
                scroll.touch(touch);
                stay
            }
            Screen::Guide | Screen::Rules(_) if is_ok => self.open_page(Page::Length, around.settings()),
            Screen::Guide if touch == Touch::Press(Key::Down) => self.show_next(Screen::Rules(top)),
            Screen::Rules(scroll) => {
                scroll.touch(touch);
                stay
            }
            Screen::Out if is_ok => {
                self.doing = Some(Work::TakeBack);
                Change::Moved.into()
            }
            Screen::Speed(None) if is_ok => self.begin(Screen::Speed(Some(0)), Work::Measure),
            Screen::Asks(asks, selected) => {
                if !is_ok {
                    *selected = step(*selected, 2, touch);
                    return Change::Moved.into();
                }
                let (asks, is_yes) = (*asks, *selected == 1);
                if is_yes { self.agree(asks, around) } else { self.back(around.settings()) }
            }
            Screen::Trouble(Does::Format, _) if is_ok => self.show_next(Screen::Asks(Asks::Format, 0)),
            Screen::Trouble(Does::Reset, _) if is_ok => self.show_next(Screen::Asks(Asks::Reset, 0)),
            Screen::Trouble(Does::Wipe, _) if is_ok => self.show_next(Screen::Asks(Asks::Wipe, 0)),
            Screen::Trouble(Does::Measure, _) if is_ok => self.begin(Screen::Speed(Some(0)), Work::Measure),
            Screen::Saved if is_ok => self.back(around.settings()),
            Screen::Code(asking) => match asking.touch(touch, around.change_device(), now) {
                Given::Going => Change::Moved.into(),
                Given::Right(After::New) => self.open_page(Page::Length, around.settings()),
                Given::Right(After::Remove) => {
                    around.change_device().code = None;
                    self.show_next(Screen::Removed)
                }
                Given::Saved => self.show_next(Screen::Saved),
            },
            Screen::Guide
            | Screen::Out
            | Screen::Speed(_)
            | Screen::Goes(..)
            | Screen::Ready { .. }
            | Screen::Trouble(..)
            | Screen::Saved
            | Screen::Removed => stay,
        }
    }

    /// What the page looks at while it is on.
    fn watches(&self) -> Option<Work> {
        Some(match &self.screen {
            Screen::List(Page::Clock | Page::FirstClock | Page::Date | Page::Alarms | Page::Alarm | Page::Days, _)
            | Screen::Asks(Asks::DeleteAlarm, _) => Work::Watch(Topic::Now, None),
            Screen::List(Page::Battery | Page::Off, _) | Screen::Battery(_) => Work::Watch(Topic::Power, None),
            Screen::List(Page::Card, _)
            | Screen::Card(_)
            | Screen::Out
            | Screen::Speed(None)
            | Screen::Asks(Asks::Format, _) => Work::Watch(Topic::Card, None),
            Screen::List(Page::Name | Page::Advanced, _) | Screen::Asks(Asks::Reset, _) | Screen::About(_) => {
                Work::Read(Topic::Facts)
            }
            Screen::Asks(Asks::Wipe, _) => Work::Watch(Topic::Facts, Some(Topic::Card)),
            _ => return None,
        })
    }

    fn find(&mut self, found: Found, around: &Around<'_, '_>) -> Step {
        match found {
            Found::Now(now) => {
                self.known.now = Some(now);
                // The page may be open while a program changes them.
                if self.follow_alarms(around.settings()) {
                    return Change::Returned.into();
                }
            }
            Found::Power(power) => self.known.power = Some(power),
            Found::Facts(facts) => self.known.facts = Some(facts),
            Found::Speeds(speeds) => {
                if let Some(wanted) = &mut self.wanted {
                    wanted.measured(&speeds);
                }
                self.screen = Screen::Speeds(speeds, Scroll::default());
            }
            Found::Trouble(trouble) => self.trouble = Some(trouble),
            Found::Card(card) => return self.find_card(card),
            Found::Also(also) => {
                if let Some(wanted) = &mut self.wanted {
                    wanted.also = also;
                }
            }
        }
        Change::Stay.into()
    }

    fn find_card(&mut self, card: CardIs) -> Step {
        if let Some(wanted) = &mut self.wanted {
            wanted.see(&card);
        }
        let kind = |card: &Option<CardIs>| card.as_ref().map(core::mem::discriminant);
        let before = kind(&self.known.card);
        let is_out = card == CardIs::None;
        self.is_gone = is_out && (self.is_gone || matches!(self.known.card, Some(CardIs::InUse(_))));
        let is_other = matches!(card, CardIs::Released { .. }) && self.known.card.as_ref() != Some(&card);
        self.known.card = Some(card);
        if before == kind(&self.known.card) || self.doing.is_some() {
            // What lives from the power of the card came or went.
            return if is_other { Change::Progress } else { Change::Stay }.into();
        }
        if matches!((&self.screen, &self.known.card), (Screen::Out, Some(CardIs::InUse(_)))) {
            // Whoever puts a card in wants to use it.
            self.go(Screen::List(Page::Card, Item::FreeSpace));
            return Change::Returned.into();
        }
        // Other rows are there now.
        Change::Keys.into()
    }

    fn fail(&mut self, does: Does) -> Step {
        let trouble = self.trouble.take().unwrap_or(Trouble::Failed);
        self.show_next(Screen::Trouble(does, trouble))
    }

    /// What a key began is over.
    fn is_over(&mut self, work: Work, ending: Ending, around: &mut Around<'_, '_>) -> Step {
        self.doing = None;
        let is_done = ending == Ending::Done;
        match work {
            Work::Watch(..) | Work::Read(_) | Work::SetTime { .. } | Work::SetDate { .. } => Change::Stay.into(),
            Work::Release if is_done => self.show_next(Screen::Out),
            Work::TakeBack if is_done => {
                self.go(Screen::List(Page::Card, Item::FreeSpace));
                Change::Returned.into()
            }
            Work::Release | Work::TakeBack => match self.trouble.take() {
                Some(Trouble::InUse) => self.show_next(Screen::Trouble(Does::Card, Trouble::InUse)),
                Some(trouble) if work == Work::TakeBack && trouble != Trouble::NoCard => {
                    self.known.card = Some(CardIs::NotRead);
                    if let Some(SdCard::Bad(_)) = around.card() {
                        // It says what failed, over the page.
                        self.go(Screen::List(Page::Card, Item::NotRead));
                        return Step::Card(CardProblem::Unusable.into());
                    }
                    self.show_next(Screen::Out)
                }
                _ => {
                    self.note = Some(const { FAILED.both() }.into());
                    Change::Moved.into()
                }
            },
            // The speeds are on the display already.
            Work::Measure if is_done && !matches!(self.screen, Screen::Speed(_)) => Change::Stay.into(),
            Work::Measure if is_done || ending == Ending::Stopped => self.show_next(Screen::Speed(None)),
            Work::Measure if matches!(self.trouble, Some(Trouble::NoCard | Trouble::OtherCard)) => {
                self.trouble = None;
                let step = self.show_next(Screen::Speed(None));
                (self.known.card, self.is_gone) = (Some(CardIs::None), true);
                step
            }
            Work::Measure => self.fail(Does::Measure),
            Work::Format { .. } if is_done => {
                // A program goes on with what it does, and nobody waits for a key.
                let puts_back = self.wanted.is_none() && around.has(REPAIR);
                self.show_next(Screen::Ready { puts_back })
            }
            Work::Format { .. } => self.fail(Does::Format),
            // The device is about to start again, and this is the last thing that it shows.
            Work::Restart(_) | Work::Reset | Work::Wipe if is_done => Change::Stay.into(),
            Work::Restart(start) => self.fail(Does::Restart(start)),
            Work::Reset => self.fail(Does::Reset),
            Work::Wipe => self.fail(Does::Wipe),
        }
    }
}

impl Area for Settings {
    const CARD: Card = Card {
        name: "settings",
        title: SETTINGS.both(),
        icon: Icon::Settings,
        is_in_menu: true,
        entries: &[
            Entry { name: "lock", words: Page::Lock.title().both() },
            Entry { name: "lock.shows", words: Page::LockShows.title().both() },
            Entry { name: "home", words: Page::Home.title().both() },
            Entry { name: "card", words: CARD.both() },
            Entry { name: "card.details", words: FREE_SPACE.both() },
            Entry { name: "card.speed", words: SPEED.both() },
            Entry { name: "card.format", words: FORMAT.both() },
            Entry { name: "clock", words: Page::Clock.title().both() },
            Entry { name: "clock.first", words: Page::FirstClock.title().both() },
            Entry { name: "alarms", words: Page::Alarms.title().both() },
            Entry { name: "display", words: Page::Display.title().both() },
            Entry { name: "battery", words: BATTERY.both() },
            Entry { name: "battery.details", words: CHARGE.both() },
            Entry { name: "battery.off", words: TURN_OFF.both() },
            Entry { name: "line", words: Page::Line.title().both() },
            Entry { name: "dolphin", words: Page::Dolphin.title().both() },
            Entry { name: "sound", words: Page::Sound.title().both() },
            Entry { name: "signals", words: Page::Signals.title().both() },
            Entry { name: "advanced", words: Page::Advanced.title().both() },
            Entry { name: "name", words: NAME.both() },
            Entry { name: "reset", words: RESET.both() },
            Entry { name: "wipe", words: DELETE_ALL.both() },
            Entry { name: "language", words: LANGUAGE.both() },
            Entry { name: "about", words: ABOUT.both() },
        ],
        files: &[],
        operations: &[
            Operation::BatteryRead,
            Operation::CardRead,
            Operation::CardRelease,
            Operation::CardUse,
            Operation::CardMeasure,
            Operation::CardFormat,
            Operation::DeviceReset,
            Operation::DeviceWipe,
        ],
        guests: &[&guests::CARD_FORMAT, &guests::RESET, &guests::WIPE],
    };
    const GUESTS: &'static [&'static dyn Posed] = &[
        &guests::CARD_FORMAT,
        &guests::RESET,
        &guests::WIPE,
        &guests::WIPED,
        &guests::NOT_THE_CARD,
        &guests::HALF_WIPED,
        &guests::ASKS,
        &guests::UNREADABLE,
        &guests::NOT_SAVED,
        &UNKEPT,
    ];
    const PARTS: u8 = 3;
    const RESIDENT: Option<u8> = Some(PLAIN);
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::Entry("battery.details"), FACTS),
        (Lead::Entry("about"), FACTS),
        (Lead::Operation(Operation::BatteryRead), FACTS),
    ];
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn part(&self) -> u8 {
        match self.screen {
            Screen::Plain(_) => PLAIN,
            Screen::Battery(_) | Screen::About(_) => FACTS,
            _ => 0,
        }
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        match part {
            PLAIN => &Small,
            FACTS => &OnlyTells,
            _ => &Whole,
        }
    }

    fn retreat(&mut self, around: &mut Around<'_, '_>) -> bool {
        self.part() == FACTS && !matches!(self.back(around.settings()), Step::Leave)
    }

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        let settings = around.settings();
        self.screen = match entry {
            "card.details" => Screen::Card(Scroll::default()),
            "card.speed" => Screen::Speed(None),
            "card.format" => Screen::Asks(Asks::Format, 0),
            "reset" => Screen::Asks(Asks::Reset, 0),
            "wipe" => Screen::Asks(Asks::Wipe, 0),
            entry => {
                let page = Page::of(entry)?;
                let item = row.and_then(|row| page.items(settings.clock.date).get(row).copied());
                Screen::List(page, item.unwrap_or(page.first(settings)))
            }
        };
        self.enter(about, settings);
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            _ if self.lack().is_some() => Says::Nothing,
            Screen::Speed(Some(_)) => Says::Signal(Signal::Working),
            Screen::Goes(..) => Says::Critical,
            Screen::Ready { .. } | Screen::Out | Screen::Saved | Screen::Removed => Says::Signal(Signal::Done),
            Screen::Trouble(..) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match &self.screen {
            Screen::Ready { puts_back: false } => Some(End::Screen(2_000)),
            Screen::Removed => Some(End::Screen(1_500)),
            _ => None,
        };
        let is_awaited = matches!(self.screen, Screen::Speed(Some(_)) | Screen::Goes(..));
        // Each of these lets a program do more than the person let it, or takes from them what does not come back.
        let is_only_for_person = match &self.screen {
            Screen::List(_, item) => matches!(
                item,
                Item::Person(_) | Item::Passcode | Item::NewPasscode | Item::RemovePasscode | Item::Steps(_)
            ),
            Screen::Asks(asks, _) => *asks != Asks::DeleteAlarm,
            Screen::Guide | Screen::Rules(_) | Screen::Code(_) | Screen::Saved => true,
            _ => false,
        };
        Nature { says, end, is_awaited, is_only_for_person, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        if touch == Touch::Press(Key::Back) && !matches!(self.screen, Screen::Typing(_)) {
            return self.back(around.settings());
        }
        if let Some(lack) = self.lack() {
            return match lack {
                Lack::NotRead if is_ok => self.show_next(Screen::Asks(Asks::Format, 0)),
                Lack::Released { .. } if is_ok => {
                    self.doing = Some(Work::TakeBack);
                    Change::Moved.into()
                }
                _ => Change::Stay.into(),
            };
        }
        match self.screen {
            Screen::List(page, item) => self.touch_list(page, item, touch, is_ok, around),
            _ => self.touch_screen(touch, is_ok, around),
        }
    }

    fn end(&mut self, around: &mut Around<'_, '_>) -> Step {
        match &self.screen {
            Screen::Ready { .. } | Screen::Removed => self.back(around.settings()),
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, around: &mut Around<'_, '_>) -> Step {
        self.doing = None;
        // It never began.
        if let Screen::Goes(..) = self.screen {
            return self.back(around.settings());
        }
        if let Screen::Speed(Some(_)) = self.screen {
            self.go(Screen::Speed(None));
            return Change::Returned.into();
        }
        self.rests = true;
        Change::Stay.into()
    }

    fn work(&self) -> Option<Work> {
        self.doing.or_else(|| self.watches().filter(|_| !self.rests))
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_>) -> Step {
        match told {
            Told::Found(found) => self.find(found, around),
            Told::Progress { done, total } => {
                let percent = (u64::from(done) * 100 / u64::from(total.max(1))).min(100) as u8;
                if let Screen::Speed(Some(now)) | Screen::Goes(_, now) = &mut self.screen {
                    *now = percent;
                }
                Change::Progress.into()
            }
            Told::Over(ending) if self.doing == Some(*work) => self.is_over(*work, ending, around),
            Told::Over(_) => {
                self.rests = true;
                Change::Stay.into()
            }
        }
    }

    fn sd_card(&mut self, _: SdCard, _: &mut Around<'_, '_>) -> Step {
        self.rests = false;
        Change::Stay.into()
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_>) -> Step {
        // What a key began went no further under the other screen, and only a key begins it again.
        self.doing = None;
        if let Screen::Speed(Some(_)) = self.screen {
            self.go(Screen::Speed(None));
        }
        if let Screen::Ready { .. } = self.screen {
            // The card may not be empty any more.
            self.go(Screen::List(Page::Card, Item::FreeSpace));
        }
        self.rests = false;
        self.follow_alarms(around.settings());
        self.note = match with {
            Returned::NotOpened(ProblemCode::TooManyOpen) => Some(const { GO_BACK_FIRST.both() }.into()),
            Returned::NotOpened(_) => Some(const { FAILED.both() }.into()),
            Returned::Left | Returned::Answer(_) => None,
        };
        Change::Returned.into()
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_>) -> Result<(), ProblemCode> {
        self.ask_for(request, around.settings())
    }

    fn found(&self) -> JobFound<'_> {
        self.job_found()
    }

    fn fold(&self) -> Option<Spot> {
        let Screen::List(page, item) = self.screen else { return None };
        Page::of(page.name())?;
        let row = page.items(DateOrder::DayFirst).iter().position(|other| *other == item)?;
        let spot = Spot::new(page.spot()).on_row(row);
        let is_inside = self.entered.is_none() && LEAVES.contains(&page.name());
        Some(if is_inside { spot.about(oxiflipper_design::Line::of(FROM_INSIDE)) } else { spot })
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes(give);
    }
}

/// Each page once, and each way that it can be another one, with made-up things in it. What only comes with another
/// setting of the device is in the tests, because a scene has none of its own.
fn scenes(give: &mut dyn FnMut(&'static str, Settings)) {
    plain::scenes(give);
    let list = |page: Page| Settings::new(Screen::List(page, page.first(&Device::default())));
    let on = |page: Page, item: Item| Settings::new(Screen::List(page, item));
    let known = |settings: Settings| Settings { known: made_up(), ..settings };
    let with_card =
        |card: CardIs, settings: Settings| Settings { known: Known { card: Some(card), ..made_up() }, ..settings };
    let with_alarms = |settings: Settings| Settings { alarms: made_up_alarms(), ..settings };
    let asks = |asks| known(Settings::new(Screen::Asks(asks, 0)));
    let top = Scroll::default;

    give("", list(Page::Index));
    give("last", on(Page::Index, Item::About));

    give("", list(Page::Display));
    give("light", on(Page::Display, Item::Set(Named::DisplayLight)));
    give("grip", on(Page::Display, Item::Set(Named::DeviceGrip)));
    give("motion", on(Page::Display, Item::Set(Named::DisplayMotion)));
    give("", list(Page::Sound));
    give("volume", on(Page::Sound, Item::Set(Named::SpeakerVolume)));

    give("", known(with_alarms(list(Page::Clock))));
    give("unknown", list(Page::Clock));
    give("", known(list(Page::FirstClock)));
    let at = |hour, minute, what| {
        Settings::new(Screen::Time {
            dial: show::dial(hour, minute, &Device::default()),
            began: Alarm::at(14, 32),
            what,
        })
    };
    give("", at(14, 32, What::Clock));
    give("changed", at(15, 32, What::Clock));
    give("wrong", at(27, 40, What::Clock));
    give("", known(list(Page::Date)));
    give("", with_alarms(list(Page::Alarms)));
    give("empty", list(Page::Alarms));
    let mut put_off = made_up_alarms();
    put_off.put(Some(0), Alarm::FIRST.put_off(Some(7 * 60 + 9)));
    give("put-off", Settings { alarms: put_off, ..on(Page::Alarms, Item::Alarm(0)) });
    give("last", with_alarms(on(Page::Alarms, Item::NewAlarm)));
    give("", with_alarms(list(Page::Alarm)));
    give("repeats", with_alarms(on(Page::Alarm, Item::Repeats)));
    give("", at(7, 0, What::NewAlarm));
    give("", with_alarms(list(Page::Days)));
    give("", with_alarms(asks(Asks::DeleteAlarm)));

    give("", known(list(Page::Battery)));
    give("restart", known(on(Page::Battery, Item::Restart)));
    give("", known(list(Page::Off)));
    let battery =
        |power| Settings { known: Known { power: Some(power), ..made_up() }, ..Settings::new(Screen::Battery(top())) };
    let power = made_up_power();
    give("", battery(Some(power)));
    give("a-lot", battery(Some(Power { milliamps: -132, ..power })));
    let charger = Some(oxiflipper_ports::machine::Charger { millivolts: 4_900, milliamps: 480 });
    let state = oxiflipper_ports::machine::Charging::Charging;
    give("charging", battery(Some(Power { charger, state, milliamps: 480, ..power })));
    let state = oxiflipper_ports::machine::Charging::Held;
    let charger = Some(oxiflipper_ports::machine::Charger { millivolts: 4_900, milliamps: 0 });
    give("held", battery(Some(Power { charger, state, milliamps: 0, ..power })));
    give("no-answer", battery(None));

    give("", known(list(Page::Card)));
    give("names", known(on(Page::Card, Item::NewNames)));
    give("reading", list(Page::Card));
    let released = |is_power_needed| CardIs::Released { is_power_needed };
    for (words, card) in [("no-card", CardIs::None), ("not-read", CardIs::NotRead), ("released", released(false))] {
        give(words, with_card(card, list(Page::Card)));
    }
    give("", known(Settings::new(Screen::Card(top()))));
    give("reading", Settings::new(Screen::Card(top())));
    give("", with_card(CardIs::None, Settings::new(Screen::Card(top()))));
    give("", Settings { is_gone: true, ..with_card(CardIs::None, Settings::new(Screen::Card(top()))) });
    give("", with_card(CardIs::NotRead, Settings::new(Screen::Card(top()))));
    give("", with_card(released(false), Settings::new(Screen::Out)));
    give("needed", with_card(released(true), Settings::new(Screen::Out)));
    give("", known(Settings::new(Screen::Speed(None))));
    give("", Settings { doing: Some(Work::Measure), ..known(Settings::new(Screen::Speed(Some(40)))) });
    let speeds = |each: u32| {
        let speed = |block: u16| {
            let written = u32::from(block) * each;
            oxiflipper_ports::machine::Speed { written, read: 5 * written / 2 }
        };
        Settings::new(Screen::Speeds(Speeds(Speeds::BLOCKS.map(speed)), top()))
    };
    give("", speeds(320));
    give("slow", speeds(90));
    for trouble in [Trouble::Failed, Trouble::Full, Trouble::Locked, Trouble::InUse] {
        give("", known(Settings::new(Screen::Trouble(Does::Measure, trouble))));
    }
    give("", asks(Asks::Format));
    give("not-read", with_card(CardIs::NotRead, Settings::new(Screen::Asks(Asks::Format, 0))));
    give("reading", Settings::new(Screen::Asks(Asks::Format, 0)));
    give("", Settings::new(Screen::Ready { puts_back: true }));
    give("no-parts", Settings::new(Screen::Ready { puts_back: false }));
    for (words, trouble) in [("", Trouble::Failed), ("locked", Trouble::Locked), ("taken-out", Trouble::OtherCard)] {
        give(words, Settings::new(Screen::Trouble(Does::Format, trouble)));
    }

    give("", list(Page::Signals));
    give("", known(list(Page::Advanced)));
    give("mods", known(on(Page::Advanced, Item::Person(Named::ModsSend))));
    give("recovery", known(on(Page::Advanced, Item::Recovery)));
    give("", Settings::new(Screen::Recovery(top())));
    give("last", known(on(Page::Advanced, Item::Favorite)));
    give("", known(list(Page::Name)));
    let typed = Keyboard::new(Alphabet::Plain, NAME_LENGTH);
    let typed = typed.with_text("Xamo").unwrap_or_else(|| Keyboard::new(Alphabet::Plain, NAME_LENGTH));
    give("", Settings::new(Screen::Typing(typed)));
    give("", asks(Asks::Reset));
    give("", asks(Asks::Wipe));
    give("no-card", with_card(CardIs::None, Settings::new(Screen::Asks(Asks::Wipe, 0))));
    give("", Settings::new(Screen::Trouble(Does::Wipe, Trouble::InUse)));
    give("", Settings::new(Screen::Trouble(Does::Reset, Trouble::Failed)));
    give("", Settings::new(Screen::Trouble(Does::Restart(Start::Again), Trouble::Failed)));

    give("", list(Page::Home));
    give("", list(Page::Lock));
    give("usb", on(Page::Lock, Item::Person(Named::LockUsb)));
    give("", asks(Asks::Usb));
    give("bluetooth", asks(Asks::Bluetooth));
    give("", asks(Asks::EraseAfterTen));
    give("", list(Page::LockShows));
    give("seconds", on(Page::LockShows, Item::Set(Named::LockShowsSeconds)));
    give("cover", on(Page::LockShows, Item::Set(Named::LockShowsSlides)));
    give("", Settings::new(Screen::Guide));
    give("", Settings::new(Screen::Rules(top())));
    give("", list(Page::Length));
    give("weak", on(Page::Length, Item::Steps(Code::SHORTEST as u8)));
    give("", list(Page::Passcode));
    give("", Settings::new(Screen::Code(Asking::current(After::New))));
    give("", Settings::new(Screen::Code(Asking::chosen(6))));
    let begun = |length| Asking::chosen(length).with(&[Key::Up, Key::Ok, Key::Left]);
    give("four", Settings::new(Screen::Code(begun(4))));
    give("ten", Settings::new(Screen::Code(begun(10))));
    give("", Settings::new(Screen::Saved));
    give("", Settings::new(Screen::Removed));

    give("", list(Page::Line));
    give("", list(Page::Dolphin));
    give("anger", on(Page::Dolphin, Item::Anger));
    give("", Settings::new(Screen::Points(Dial::new("0120"))));

    give("", on(Page::Language, Item::Language(Language::English)));
    give("", Settings::new(Screen::About(None)));
    give("", known(Settings::new(Screen::About(Some(top())))));
    give("rest", known(Settings::new(Screen::About(Some(Scroll::down(24))))));
    give("marks", known(Settings::new(Screen::About(Some(Scroll::down(29))))));
    give("unknown", Settings::new(Screen::About(Some(top()))));
}

fn made_up_power() -> Power {
    Power {
        percent: 82,
        state: oxiflipper_ports::machine::Charging::InUse,
        milliamps: -45,
        millivolts: 4_020,
        charger: None,
        temperature: 246,
        health: 96,
        on_for: 11_520,
    }
}

fn made_up_alarms() -> Alarms {
    let mut alarms = Alarms::default();
    for (hour, minute, days, is_on) in
        [(7, 0, Days::EVERY, true), (9, 30, Days::WEEKEND, true), (22, 15, Days::NONE, false)]
    {
        let mut alarm = Alarm::at(hour, minute).unwrap_or(Alarm::FIRST);
        (alarm.days, alarm.is_on) = (days, is_on);
        alarms.put(None, alarm);
    }
    alarms
}

fn made_up() -> Known {
    let now = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 0 };
    Known {
        now: Some(now),
        power: Some(Some(made_up_power())),
        card: Some(CardIs::InUse(oxiflipper_ports::machine::CardFacts {
            name: Text::of("CARTAO"),
            format: Text::of("FAT32"),
            kilobytes: 31_900_000,
            free_kilobytes: 12_400_000,
            maker: Text::of("SanDisk"),
            product: Text::of("SD32G"),
            revision: (8, 5),
            serial: 0x5a3f_01b2,
            month: 3,
            year: 2024,
            is_locked: false,
        })),
        facts: Some(Facts {
            name: Text::of("Xamo"),
            made: now,
            commit: Text::of("8188af5 main"),
            api: Text::of("1.2"),
            radio: Text::of("1.20.0 light"),
            hardware: Text::of("f7 13.F7B9C6"),
            region: Text::of("BR"),
            case: oxiflipper_ports::machine::Case::White,
            serial: Text::of("80E1260A3F01"),
            own_free_kilobytes: Some(41),
            apps_free_kilobytes: 212,
        }),
    }
}
