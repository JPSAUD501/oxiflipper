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
    Area, At, Both, Card, CardProblem, Change, Code, End, Ending, Entry, Language, Nature, NoOptions, Returned, Route,
    Says, SdCard, Settings as Device, Shown, Sight, Spot, Step, To, Told, Wish,
    settings::{Alarm, Alarms, DateOrder, Days, OwnName},
    words::{LANGUAGE, card, common},
};

mod agent;
mod guests;
mod hand;
mod news;
mod passcode;
mod ringer;
mod rows;
mod say;
mod show;
mod work;

use agent::Wanted;
pub use agent::answer;
use hand::{Hand, Next, Of};
pub use news::{Changed, News};
use passcode::{After, Asking, Given};
pub use ringer::Ringer;
use rows::{ABOUT, BATTERY, DELETE_ALL, FORMAT, Item, NAME, Note, Page, RESET, SPEED, Seen, TURN_OFF};
use say::short;
pub use work::{Found, Topic, Work, run};

type Around<'a, 'b> = oxiflipper_ui::Around<'a, 'b, NoOptions>;

pub struct Settings {
    screen: Screen,
    known: Known,
    /// As the device has them, which this page alone changes.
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
    note: Note,
    /// Where the person came from elsewhere, and goes back from.
    entered: Option<&'static str>,
    /// What a program asked for, when one did.
    wanted: Option<Wanted>,
}

/// What the works found so far.
#[derive(Default)]
struct Known {
    now: Option<Stamp>,
    /// The gauge may give no answer.
    power: Option<Option<Power>>,
    card: Option<CardIs>,
    facts: Option<Facts>,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard and the rows in")]
enum Screen {
    List(Page, Item),
    Time {
        dial: Dial,
        /// What it said at first, when that is no reason to set it.
        began: Option<Alarm>,
        what: What,
    },
    Points(Dial),
    Typing(Keyboard),
    Battery(Scroll),
    Card(Scroll),
    About(Scroll),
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
    /// How it went, once the device started again.
    Wiped {
        is_all: bool,
    },
    Trouble(Does, Trouble),
    /// What a passcode is good for.
    Guide(Scroll),
    Code(Asking),
    Saved,
    Removed,
    Hand(Hand),
}

/// Whose time a dial has.
#[derive(Clone, Copy)]
enum What {
    Clock,
    /// Without a place it is a new one.
    Alarm(Option<usize>),
}

/// What is asked before it is done.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    DeleteAlarm,
    Format,
    Reset,
    Wipe,
    Usb,
    Bluetooth,
    EraseAfterTen,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    /// It lets go of the card, or takes it back.
    Card,
    Measure,
    Format,
    Restart,
    Reset,
    Wipe,
}

/// Why a screen about the card has nothing to show.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lack {
    Missing,
    Gone,
    NotRead,
    Released,
}

/// Back from these goes to where the person came from. From any other page it goes up in Settings.
const LEAVES: [&str; 14] = [
    "about",
    "battery.details",
    "battery.off",
    "card",
    "card.details",
    "card.format",
    "card.speed",
    "clock.first",
    "home.arrows",
    "home.favorites",
    "home.menu",
    "reset",
    "wipe",
    "wiped",
];
/// Said with a [`Spot`] for one of these, when the person came to it from inside Settings.
const FROM_INSIDE: &str = "inside";
/// The same for what is at hand, when the person came from elsewhere. With a row and neither of the two that row is
/// carried.
const FROM_ELSEWHERE: &str = "elsewhere";
/// Said with "wiped", when some of the card may still be there.
const SOME_IS_LEFT: &str = "some";
/// Screens of other areas that keys lead to from here.
const REPAIR: &str = "update.repair";
const INTRO: &str = "home.start.language";

/// The longest name that phones and USB take.
const NAME_LENGTH: usize = 8;
const YEARS: core::ops::RangeInclusive<u16> = 2000..=2099;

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

    fn open(&mut self, screen: Screen) -> Step {
        self.go(screen);
        Change::Opened.into()
    }

    fn open_page(&mut self, page: Page, settings: &Device) -> Step {
        self.open(Screen::List(page, page.first(settings)))
    }

    fn begin(&mut self, screen: Screen, work: Work) -> Step {
        self.go(screen);
        self.doing = Some(work);
        Change::Opened.into()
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
            Screen::Wiped { .. } => "wiped",
            Screen::Hand(hand) => hand.of().name(),
            _ => "",
        }
    }

    /// Where Back goes, if that is in Settings.
    fn parent(&self, settings: &Device) -> Option<(Page, Item)> {
        if self.entered == Some(self.place()) {
            return None;
        }
        let clock = if self.entered == Some(Page::FirstClock.name()) { Page::FirstClock } else { Page::Clock };
        let lock = (Page::Lock, Item::Passcode);
        Some(match &self.screen {
            Screen::List(page, _) => match page {
                Page::Index => return None,
                Page::Date => (clock, Item::Date),
                Page::Alarms => (Page::Clock, Item::Open(Page::Alarms)),
                Page::Alarm => (Page::Alarms, Item::Alarm(self.alarm)),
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
            Screen::Time { what: What::Alarm(None), .. } => (Page::Alarms, Item::NewAlarm),
            Screen::Time { what: What::Alarm(Some(_)), .. } => (Page::Alarm, Item::AlarmTime),
            Screen::Points(_) => (Page::Dolphin, Item::Points),
            Screen::Typing(_) => (Page::Name, Item::TypeName),
            Screen::Battery(_) => (Page::Battery, Item::Charge),
            Screen::Card(_) | Screen::Ready { .. } => (Page::Card, Item::FreeSpace),
            Screen::About(_) => (Page::Index, Item::About),
            Screen::Out => (Page::Card, Item::UseCard),
            Screen::Trouble(Does::Card, _) => (Page::Card, Item::TakeOut),
            Screen::Speed(_) | Screen::Speeds(..) | Screen::Trouble(Does::Measure, _) => (Page::Card, Item::Speed),
            Screen::Asks(Asks::Format, _) | Screen::Trouble(Does::Format, _) => (Page::Card, Item::Format),
            Screen::Trouble(Does::Restart, _) => (Page::Battery, Item::Restart),
            Screen::Asks(Asks::Reset, _) | Screen::Trouble(Does::Reset, _) => (Page::Advanced, Item::Reset),
            Screen::Asks(Asks::Wipe, _) | Screen::Trouble(Does::Wipe, _) => (Page::Advanced, Item::Wipe),
            Screen::Asks(Asks::DeleteAlarm, _) => (Page::Alarm, Item::DeleteAlarm),
            Screen::Asks(Asks::Usb, _) => (Page::Lock, Item::Person(rows::LOCK_USB)),
            Screen::Asks(Asks::Bluetooth, _) => (Page::Lock, Item::Person(rows::LOCK_BLUETOOTH)),
            Screen::Asks(Asks::EraseAfterTen, _) => (Page::Lock, Item::Person(rows::ERASE_AFTER_TEN)),
            Screen::Guide(_) | Screen::Saved | Screen::Removed => lock,
            Screen::Code(asking) => match asking.after() {
                Some(After::New) => (Page::Passcode, Item::NewPasscode),
                Some(After::Remove) => (Page::Passcode, Item::RemovePasscode),
                None => (Page::Length, Item::Steps(asking.length(settings))),
            },
            Screen::Hand(hand) => (Page::Home, Item::Hand(hand.of())),
            // No key gets here.
            Screen::Goes(..) => (Page::Index, Item::Open(Page::Advanced)),
            Screen::Wiped { .. } => return None,
        })
    }

    fn back(&mut self, settings: &Device) -> Step {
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
                CardIs::Released => Some(Lack::Released),
                CardIs::NotRead | CardIs::Starting | CardIs::InUse(_) => None,
            },
            (Screen::Out, CardIs::NotRead) => Some(Lack::NotRead),
            _ => None,
        }
    }

    fn keep_alarm(&mut self, at: Option<usize>, alarm: Alarm, settings: &mut Device) -> Option<usize> {
        settings.alarms.put(at, alarm);
        self.alarms.put(at, alarm)
    }

    /// Changes the alarm that is open.
    fn change_alarm(&mut self, settings: &mut Device, change: impl FnOnce(&mut Alarm)) -> Step {
        if let Some(mut alarm) = self.alarms.get(self.alarm) {
            change(&mut alarm);
            self.keep_alarm(Some(self.alarm), alarm, settings);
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
        self.note = done.err().map(hand::reason);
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
            Item::Set(name) if rows::is_idle(settings, name) => return None,
            Item::Set(name) if rows::is_number(settings, name) => {
                rows::change(settings, name, steps);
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
                Item::Set("device.grip") => {
                    settings.turn_with(if steps < 0 { Key::Left } else { Key::Ok });
                    Change::Moved.into()
                }
                Item::Person(rows::LOCK_USB) if !settings.lock.usb => self.open(Screen::Asks(Asks::Usb, 0)),
                Item::Person(rows::LOCK_BLUETOOTH) if !settings.lock.bluetooth => {
                    self.open(Screen::Asks(Asks::Bluetooth, 0))
                }
                Item::Person(rows::ERASE_AFTER_TEN) if !settings.lock.erase_after_ten => {
                    self.open(Screen::Asks(Asks::EraseAfterTen, 0))
                }
                Item::Set(name) | Item::Person(name) => {
                    rows::change(settings, name, steps);
                    Change::Moved.into()
                }
                Item::NewNames => {
                    rows::change_new_names(settings, steps);
                    Change::Moved.into()
                }
                Item::AlarmOn => self.change_alarm(settings, |alarm| *alarm = alarm.turned()),
                Item::On(day) => self.change_alarm(settings, |alarm| alarm.days = alarm.days.turned(day)),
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
            Item::Hand(of) => return self.open(Screen::Hand(Hand::new(of))),
            Item::Area(screen, _) => return Step::Go(Route::to(screen)),
            Item::About => return self.open(Screen::About(top())),
            Item::Language(language) => {
                around.change_device().language = language;
                return self.back(around.settings());
            }
            Item::Save => return Step::Leave,
            Item::Time => {
                let began = self.known.now.and_then(|now| Alarm::at(now.hour, now.minute));
                let at = began.unwrap_or(Alarm::FIRST);
                let dial = show::dial(at.hour(), at.minute(), around.settings());
                return self.open(Screen::Time { dial, began, what: What::Clock });
            }
            Item::Date => {
                self.day = None;
                return self.open_page(Page::Date, around.settings());
            }
            Item::Alarm(at) => {
                self.alarm = at;
                return self.open_page(Page::Alarm, around.settings());
            }
            Item::NewAlarm | Item::AlarmTime => {
                let at = (item == Item::AlarmTime).then_some(self.alarm);
                let alarm = at.and_then(|at| self.alarms.get(at)).unwrap_or(Alarm::FIRST);
                let dial = show::dial(alarm.hour(), alarm.minute(), around.settings());
                return self.open(Screen::Time { dial, began: None, what: What::Alarm(at) });
            }
            Item::Repeats => return self.open_page(Page::Days, around.settings()),
            Item::DeleteAlarm => return self.open(Screen::Asks(Asks::DeleteAlarm, 0)),
            Item::Charge => return self.open(Screen::Battery(top())),
            Item::Restart => return self.begin(Screen::Goes(Does::Restart, 0), Work::Restart(Start::Again)),
            Item::Recovery => return self.begin(Screen::Goes(Does::Restart, 0), Work::Restart(Start::Recovery)),
            Item::TurnOff => around.asks(Wish::TurnOff),
            Item::LockKeys => around.asks(Wish::LockKeys),
            Item::LockAndTurnOff => around.asks(Wish::LockAndTurnOff),
            Item::FreeSpace => return self.open(Screen::Card(top())),
            // The page stays until it is done, which takes a moment only while a file is still open.
            Item::TakeOut => self.doing = Some(Work::Release),
            Item::UseCard => self.doing = Some(Work::TakeBack),
            Item::Speed => return self.begin(Screen::Speed(Some(0)), Work::Measure),
            Item::Format | Item::NotRead => return self.open(Screen::Asks(Asks::Format, 0)),
            Item::RealName => {
                around.change_device().identity.name = OwnName::default();
                around.change_device().identity.address = false;
            }
            Item::TypeName => {
                let name = Text::<NAME_LENGTH>::of(rows::name(around.settings(), &self.known));
                let empty = || Keyboard::new(Alphabet::Plain, NAME_LENGTH);
                return self.open(Screen::Typing(empty().with_text(name.as_str()).unwrap_or_else(empty)));
            }
            Item::Reset => return self.open(Screen::Asks(Asks::Reset, 0)),
            Item::Wipe => return self.open(Screen::Asks(Asks::Wipe, 0)),
            Item::Passcode if around.settings().code.is_some() => {
                return self.open_page(Page::Passcode, around.settings());
            }
            Item::Passcode => return self.open(Screen::Guide(top())),
            Item::NewPasscode => {
                return self.open(Screen::Code(Asking::current(After::New, around.settings(), around.now)));
            }
            Item::RemovePasscode => {
                return self.open(Screen::Code(Asking::current(After::Remove, around.settings(), around.now)));
            }
            Item::Steps(length) => return self.open(Screen::Code(Asking::chosen(length))),
            Item::Points => {
                let dial = Dial::new(short!("{:04}", around.home().dolphin.points()).as_str());
                return self.open(Screen::Points(dial));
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
                settings.alarms.remove(self.alarm);
                self.alarms.remove(self.alarm);
                // The one that took its place, or the last one.
                let at = self.alarm.min(self.alarms.count().saturating_sub(1));
                self.go(Screen::List(Page::Alarms, Item::Alarm(at)));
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
            What::Alarm(place) => {
                let old = place.and_then(|place| self.alarms.get(place)).unwrap_or(Alarm::FIRST);
                let place = self.keep_alarm(place, old.moved_to(at), settings);
                if let (What::Alarm(None), Some(new)) = (what, place) {
                    self.go(Screen::List(Page::Alarms, Item::Alarm(new)));
                    return Change::Returned.into();
                }
                self.back(settings)
            }
        }
    }

    fn touch_hand(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        self.note = None;
        let Screen::Hand(hand) = &mut self.screen else { return Change::Stay.into() };
        match hand.touch(touch, is_ok, around) {
            Next::Stays(change) => change.into(),
            Next::Leaves => self.back(around.settings()),
            Next::Goes(route) => Step::Go(route),
            Next::Resets => {
                self.doing = Some(Work::ResetMenu);
                Change::Moved.into()
            }
        }
    }

    fn touch_screen(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        let (Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key) | Touch::Release(key)) = touch;
        let is_step = matches!(touch, Touch::Press(_) | Touch::Repeat(_));
        let stay = Change::Stay.into();
        match &mut self.screen {
            Screen::List(..) | Screen::Hand(_) => stay,
            Screen::Time { dial, what, .. } => {
                if let (true, Some(at)) = (is_ok, show::read(dial)) {
                    let what = *what;
                    return self.set_time(at, what, around.change_device());
                }
                if !is_step {
                    return stay;
                }
                dial.press(key);
                Change::Moved.into()
            }
            Screen::Points(dial) => {
                if is_ok {
                    let points = dial.text().parse().unwrap_or(0);
                    around.home().dolphin.set_points(points);
                    return self.back(around.settings());
                }
                if !is_step {
                    return stay;
                }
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
            Screen::About(_) if is_ok && around.has(INTRO) => Step::Go(Route::to(INTRO)),
            Screen::Ready { puts_back: true } if is_ok => Step::Go(Route::to(REPAIR)),
            Screen::Battery(scroll) | Screen::Card(scroll) | Screen::About(scroll) | Screen::Speeds(_, scroll) => {
                scroll.touch(touch);
                stay
            }
            Screen::Guide(_) if is_ok => self.open_page(Page::Length, around.settings()),
            Screen::Guide(scroll) => {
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
            Screen::Trouble(Does::Format, _) if is_ok => self.open(Screen::Asks(Asks::Format, 0)),
            Screen::Trouble(Does::Measure, _) if is_ok => self.begin(Screen::Speed(Some(0)), Work::Measure),
            Screen::Saved if is_ok => self.back(around.settings()),
            Screen::Code(asking) => match asking.touch(touch, around.now, around.change_device()) {
                Given::Going => Change::Moved.into(),
                Given::Right(After::New) => self.open_page(Page::Length, around.settings()),
                Given::Right(After::Remove) => {
                    around.change_device().code = None;
                    self.open(Screen::Removed)
                }
                Given::Saved => self.open(Screen::Saved),
            },
            Screen::Out
            | Screen::Speed(_)
            | Screen::Goes(..)
            | Screen::Ready { .. }
            | Screen::Wiped { .. }
            | Screen::Trouble(..)
            | Screen::Saved
            | Screen::Removed => stay,
        }
    }

    /// What the page looks at while it is on.
    fn watches(&self) -> Option<Work> {
        Some(match &self.screen {
            Screen::List(Page::Clock | Page::FirstClock | Page::Date, _) => Work::Watch(&[Topic::Now]),
            Screen::List(Page::Battery | Page::Off, _) | Screen::Battery(_) => Work::Watch(&[Topic::Power]),
            Screen::List(Page::Card, _)
            | Screen::Card(_)
            | Screen::Out
            | Screen::Speed(None)
            | Screen::Asks(Asks::Format, _) => Work::Watch(&[Topic::Card]),
            Screen::List(Page::Name | Page::Advanced, _) | Screen::Asks(Asks::Reset, _) => Work::Read(Topic::Facts),
            Screen::Asks(Asks::Wipe, _) => Work::Watch(&[Topic::Facts, Topic::Card]),
            Screen::About(_) => Work::Watch(&[Topic::Facts, Topic::Power]),
            Screen::Hand(hand) => return hand.wants().map(Work::Rows),
            _ => return None,
        })
    }

    fn find(&mut self, found: Found, around: &Around<'_, '_>) -> Step {
        match found {
            Found::Now(now) => {
                self.known.now = Some(now);
                // The page may be open while a program changes them.
                self.alarms = around.settings().alarms;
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
            Found::Row(_) | Found::Count(_) => {
                if let Screen::Hand(hand) = &mut self.screen {
                    return hand.find(found).into();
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
        self.known.card = Some(card);
        if before == kind(&self.known.card) || self.doing.is_some() {
            return Change::Stay.into();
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
        self.open(Screen::Trouble(does, trouble))
    }

    /// What a key began is over.
    fn is_over(&mut self, work: Work, ending: Ending, around: &mut Around<'_, '_>) -> Step {
        self.doing = None;
        let is_done = ending == Ending::Done;
        match work {
            Work::Watch(_) | Work::Read(_) | Work::Rows(_) | Work::SetTime { .. } | Work::SetDate { .. } => {
                Change::Stay.into()
            }
            Work::ResetMenu => match &mut self.screen {
                Screen::Hand(hand) => hand.was_reset(ending, around).into(),
                _ => Change::Stay.into(),
            },
            Work::Release if is_done => {
                let step = self.open(Screen::Out);
                self.known.card = Some(CardIs::Released);
                step
            }
            Work::TakeBack if is_done => {
                self.go(Screen::List(Page::Card, Item::FreeSpace));
                Change::Returned.into()
            }
            Work::Release | Work::TakeBack => match self.trouble.take() {
                Some(Trouble::InUse) => self.open(Screen::Trouble(Does::Card, Trouble::InUse)),
                Some(trouble) if work == Work::TakeBack && trouble != Trouble::NoCard => {
                    self.known.card = Some(CardIs::NotRead);
                    if let Some(SdCard::Bad(_)) = around.card() {
                        // It says what failed, over the page.
                        self.go(Screen::List(Page::Card, Item::NotRead));
                        return Step::Card(CardProblem::Unusable.into());
                    }
                    self.open(Screen::Out)
                }
                _ => {
                    self.note = Some(common::FAILED);
                    Change::Moved.into()
                }
            },
            // The speeds are on the display already.
            Work::Measure if is_done && !matches!(self.screen, Screen::Speed(_)) => Change::Stay.into(),
            Work::Measure if is_done || ending == Ending::Stopped => self.open(Screen::Speed(None)),
            Work::Measure if matches!(self.trouble, Some(Trouble::NoCard | Trouble::OtherCard)) => {
                self.trouble = None;
                let step = self.open(Screen::Speed(None));
                (self.known.card, self.is_gone) = (Some(CardIs::None), true);
                step
            }
            Work::Measure => self.fail(Does::Measure),
            Work::Format { .. } if is_done => {
                // A program goes on with what it does, and nobody waits for a key.
                let puts_back = self.wanted.is_none() && around.has(REPAIR);
                self.open(Screen::Ready { puts_back })
            }
            Work::Format { .. } => self.fail(Does::Format),
            // The device is about to start again, and this is the last thing that it shows.
            Work::Restart(_) | Work::Reset | Work::Wipe if is_done => Change::Stay.into(),
            Work::Restart(_) => self.fail(Does::Restart),
            Work::Reset => self.fail(Does::Reset),
            Work::Wipe => self.fail(Does::Wipe),
        }
    }
}

impl Area for Settings {
    const CARD: Card = Card {
        name: "settings",
        title: rows::SETTINGS,
        icon: Icon::Settings,
        is_in_menu: true,
        entries: &[
            Entry { name: "lock", words: Page::Lock.title() },
            Entry { name: "lock.shows", words: Page::LockShows.title() },
            Entry { name: "home", words: Page::Home.title() },
            Entry { name: "card", words: card::TITLE },
            Entry { name: "card.details", words: Both("Free space", "Espaço livre") },
            Entry { name: "card.speed", words: SPEED },
            Entry { name: "card.format", words: FORMAT },
            Entry { name: "clock", words: Page::Clock.title() },
            Entry { name: "clock.first", words: Page::FirstClock.title() },
            Entry { name: "alarms", words: Page::Alarms.title() },
            Entry { name: "display", words: Page::Display.title() },
            Entry { name: "battery", words: BATTERY },
            Entry { name: "battery.details", words: rows::CHARGE },
            Entry { name: "battery.off", words: TURN_OFF },
            Entry { name: "line", words: Page::Line.title() },
            Entry { name: "dolphin", words: Page::Dolphin.title() },
            Entry { name: "sound", words: Page::Sound.title() },
            Entry { name: "advanced", words: Page::Advanced.title() },
            Entry { name: "name", words: NAME },
            Entry { name: "reset", words: RESET },
            Entry { name: "wipe", words: DELETE_ALL },
            Entry { name: "wiped", words: DELETE_ALL },
            Entry { name: "language", words: LANGUAGE },
            Entry { name: "about", words: ABOUT },
            Entry { name: "home.favorites", words: Of::Favorites.title() },
            Entry { name: "home.menu", words: Of::Menu.title() },
            Entry { name: "home.arrows", words: Of::Arrows.title() },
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
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(to: To<'_>, around: &mut Around<'_, '_>) -> Option<Self> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        let settings = around.settings();
        let mut area = Self::new(match entry {
            "battery.details" => Screen::Battery(Scroll::default()),
            "card.details" => Screen::Card(Scroll::default()),
            "card.speed" => Screen::Speed(None),
            "card.format" => Screen::Asks(Asks::Format, 0),
            "reset" => Screen::Asks(Asks::Reset, 0),
            "wipe" => Screen::Asks(Asks::Wipe, 0),
            "wiped" => Screen::Wiped { is_all: about != SOME_IS_LEFT },
            "about" => Screen::About(Scroll::default()),
            entry if let Some(of) = Of::find(entry) => {
                let is_visit = !matches!(about, FROM_INSIDE | FROM_ELSEWHERE);
                Screen::Hand(match row {
                    Some(row) if is_visit => Hand::carrying(of, row),
                    row => Hand::on(of, row.unwrap_or(0)),
                })
            }
            entry => {
                let page = Page::of(entry)?;
                let item = row.and_then(|row| page.items(settings.clock.date).get(row).copied());
                Screen::List(page, item.unwrap_or(page.first(settings)))
            }
        });
        area.alarms = settings.alarms;
        let place = area.place();
        area.entered = Some(place).filter(|place| LEAVES.contains(place) && about != FROM_INSIDE);
        Some(area)
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            _ if self.lack().is_some() => Says::Nothing,
            Screen::Speed(Some(_)) => Says::Signal(Signal::Working),
            Screen::Goes(..) => Says::Critical,
            Screen::Ready { .. } | Screen::Wiped { is_all: true } | Screen::Saved | Screen::Removed => {
                Says::Signal(Signal::Done)
            }
            Screen::Trouble(..) | Screen::Wiped { is_all: false } => Says::Signal(Signal::Failed),
            Screen::Hand(hand) => hand.says(),
            _ => Says::Nothing,
        };
        let end = match &self.screen {
            Screen::Ready { puts_back: false } => Some(End::Screen(2_000)),
            Screen::Removed => Some(End::Screen(1_500)),
            Screen::Code(asking) => asking.wait().map(End::Screen),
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
            Screen::Guide(_) | Screen::Code(_) | Screen::Saved => true,
            _ => false,
        };
        Nature { says, end, is_awaited, is_only_for_person, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        if let Screen::Hand(_) = self.screen {
            return self.touch_hand(touch, is_ok, around);
        }
        if touch == Touch::Press(Key::Back) && !matches!(self.screen, Screen::Typing(_)) {
            return self.back(around.settings());
        }
        if let Some(lack) = self.lack() {
            return match lack {
                Lack::NotRead if is_ok => {
                    self.entered = None;
                    self.open_page(Page::Card, around.settings())
                }
                Lack::Released if is_ok => {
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
        match &mut self.screen {
            Screen::Ready { .. } | Screen::Removed => self.back(around.settings()),
            Screen::Code(asking) => {
                asking.has_waited();
                Change::Moved.into()
            }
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

    fn begins(&mut self, work: &Work) {
        if let (Work::Rows(part), Screen::Hand(hand)) = (work, &mut self.screen) {
            hand.begins(*part);
        }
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
            Told::Over(ending) => {
                match &mut self.screen {
                    // There may be more of them to read, for the row that the person is on by now.
                    Screen::Hand(hand) => return hand.is_over(ending).into(),
                    _ => self.rests = true,
                }
                Change::Stay.into()
            }
        }
    }

    fn sd_card(&mut self, _: SdCard, _: &mut Around<'_, '_>) -> Step {
        match &mut self.screen {
            Screen::Hand(hand) => {
                hand.read_again();
                Change::Keys.into()
            }
            _ => {
                self.rests = false;
                Change::Stay.into()
            }
        }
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
        (self.rests, self.alarms) = (false, around.settings().alarms);
        self.note = match with {
            Returned::NotOpened(ProblemCode::TooManyOpen) => Some(common::TOO_MANY),
            Returned::NotOpened(_) => Some(common::FAILED),
            Returned::Left | Returned::Answer(_) => None,
        };
        if let Screen::Hand(hand) = &mut self.screen {
            // It may be another list by now.
            hand.read_again();
            if let Returned::Answer(answer) = with {
                hand.picked(answer, around);
            }
        }
        Change::Returned.into()
    }

    fn ask(request: &Request<'_>, around: &mut Around<'_, '_>) -> Result<Self, ProblemCode> {
        Self::for_program(request, around.settings())
    }

    fn found(&self) -> JobFound<'_> {
        self.job_found()
    }

    fn fold(&self) -> Option<Spot> {
        if let Screen::Hand(hand) = &self.screen {
            let from = if self.entered.is_none() { FROM_INSIDE } else { FROM_ELSEWHERE };
            return hand
                .row()
                .map(|row| Spot::new(hand.of().spot()).on_row(row).about(oxiflipper_design::Line::of(from)));
        }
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
    give("light", on(Page::Display, Item::Set("display.light")));
    give("grip", on(Page::Display, Item::Set("device.grip")));
    give("", list(Page::Sound));
    give("volume", on(Page::Sound, Item::Set("speaker.volume")));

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
    give("", at(7, 0, What::Alarm(None)));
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
    for (words, card) in [("no-card", CardIs::None), ("not-read", CardIs::NotRead), ("released", CardIs::Released)] {
        give(words, with_card(card, list(Page::Card)));
    }
    give("", known(Settings::new(Screen::Card(top()))));
    give("reading", Settings::new(Screen::Card(top())));
    give("", with_card(CardIs::None, Settings::new(Screen::Card(top()))));
    give("", Settings { is_gone: true, ..with_card(CardIs::None, Settings::new(Screen::Card(top()))) });
    give("", with_card(CardIs::NotRead, Settings::new(Screen::Card(top()))));
    give("", with_card(CardIs::Released, Settings::new(Screen::Out)));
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

    give("", known(list(Page::Advanced)));
    give("mods", known(on(Page::Advanced, Item::Person("mods.send"))));
    give("recovery", known(on(Page::Advanced, Item::Recovery)));
    give("last", known(on(Page::Advanced, Item::Favorite)));
    give("", known(list(Page::Name)));
    let typed = Keyboard::new(Alphabet::Plain, NAME_LENGTH);
    let typed = typed.with_text("Xamo").unwrap_or_else(|| Keyboard::new(Alphabet::Plain, NAME_LENGTH));
    give("", Settings::new(Screen::Typing(typed)));
    give("", asks(Asks::Reset));
    give("", asks(Asks::Wipe));
    give("no-card", with_card(CardIs::None, Settings::new(Screen::Asks(Asks::Wipe, 0))));
    give("", Settings::new(Screen::Wiped { is_all: true }));
    give("some", Settings::new(Screen::Wiped { is_all: false }));
    give("", Settings::new(Screen::Trouble(Does::Reset, Trouble::Failed)));
    give("", Settings::new(Screen::Trouble(Does::Restart, Trouble::Failed)));

    give("", list(Page::Home));
    hand::scenes(&mut |words, hand| give(words, Settings::new(Screen::Hand(hand))));
    give("", list(Page::Lock));
    give("usb", on(Page::Lock, Item::Person(rows::LOCK_USB)));
    give("", asks(Asks::Usb));
    give("bluetooth", asks(Asks::Bluetooth));
    give("", asks(Asks::EraseAfterTen));
    give("", list(Page::LockShows));
    give("seconds", on(Page::LockShows, Item::Set("lock_shows.seconds")));
    give("", Settings::new(Screen::Guide(top())));
    give("", list(Page::Length));
    give("weak", on(Page::Length, Item::Steps(Code::SHORTEST)));
    give("", list(Page::Passcode));
    give("", Settings::new(Screen::Code(Asking::current(After::New, &Device::default(), 0))));
    give("", Settings::new(Screen::Code(Asking::chosen(6))));
    give("", Settings::new(Screen::Saved));
    give("", Settings::new(Screen::Removed));

    give("", list(Page::Line));
    give("", list(Page::Dolphin));
    give("anger", on(Page::Dolphin, Item::Anger));
    give("", Settings::new(Screen::Points(Dial::new("0120"))));

    give("", on(Page::Language, Item::Language(Language::English)));
    give("", known(Settings::new(Screen::About(top()))));
    give("rest", known(Settings::new(Screen::About(Scroll::down(24)))));
    give("unknown", Settings::new(Screen::About(top())));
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
            format: "FAT32",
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
