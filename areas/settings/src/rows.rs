// SPDX-License-Identifier: GPL-3.0-only

//! The pages that are lists: which rows each one has, when a row is there, and what it says. What a row changes is a
//! setting of the device, so its words, its values and who may change it come from there.

use oxiflipper_design::{Action, Detail, Icon, Label, Name, Row, Text};
use oxiflipper_ports::machine::CardIs;
use oxiflipper_ui::{
    By, Dolphin, Groups, Language, Mood, Settings as Device, Sight, Stays, Target, Words,
    options::{Kind, LONGEST, NoOptions},
    settings::{Alarms, DateOrder, Hours, NamesBy},
};

use crate::{
    Known,
    say::{self, NOTHING, Short, short},
    words::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Page {
    Index,
    Lock,
    LockShows,
    Passcode,
    /// How many keys a new one has.
    Length,
    Home,
    Card,
    Clock,
    /// As the first start of the device shows it.
    FirstClock,
    Date,
    Alarms,
    Alarm,
    Days,
    Display,
    Battery,
    /// The same page, on the row that turns the device off.
    Off,
    Line,
    Dolphin,
    Sound,
    /// What other areas have to set about what they send, and about the pins.
    Signals,
    Advanced,
    Name,
    Language,
}

/// What a page keeps of a name, because the name itself goes with the code of the page.
macro_rules! names {
    ($(#[$note:meta])* $Names:ident $($Name:ident $name:literal)+) => {
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub(crate) enum $Names {
            $($Name,)+
        }

        impl $Names {
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$Name => $name,)+
                }
            }
        }
    };
}

names! {
    /// A setting of the device that a row changes.
    Named
    LockAfter "lock.after"
    LockAsks "lock.asks"
    LockWaitsForLink "lock.waits_for_link"
    LockAtStart "lock.at_start"
    LockTurnsOff "lock.turns_off"
    LockUsb "lock.usb"
    LockBluetooth "lock.bluetooth"
    LockEraseAfterTen "lock.erase_after_ten"
    LockShowsTime "lock_shows.time"
    LockShowsSeconds "lock_shows.seconds"
    LockShowsDate "lock_shows.date"
    LockShowsLine "lock_shows.line"
    LockShowsHint "lock_shows.hint"
    LockShowsDolphin "lock_shows.dolphin"
    LockShowsMotion "lock_shows.motion"
    LockShowsSlides "lock_shows.slides"
    HomeOpensOn "home.opens_on"
    ClockHours "clock.hours"
    ClockMidnight "clock.midnight"
    ClockDate "clock.date"
    DisplayStaysLit "display.stays_lit"
    DeviceGrip "device.grip"
    DisplayDark "display.dark"
    DisplayLight "display.light"
    DisplayContrast "display.contrast"
    DisplayStatusLight "display.status_light"
    DisplayMotion "display.motion"
    PowerOffAfter "power.off_after"
    PowerChargeUpTo "power.charge_up_to"
    LineBattery "line.battery"
    LineClock "line.clock"
    LineMarks "line.marks"
    LineFrame "line.frame"
    LineDarkBand "line.dark_band"
    DolphinAngrierAfter "dolphin.angrier_after"
    DolphinAlwaysHappy "dolphin.always_happy"
    DeviceSound "device.sound"
    VibrationKeys "vibration.keys"
    VibrationWhen "vibration.when"
    VibrationOn "vibration.on"
    VibrationTicks "vibration.ticks"
    SpeakerVolume "speaker.volume"
    SpeakerKeys "speaker.keys"
    ModsSend "mods.send"
    AdvancedUnits "advanced.units"
    AdvancedLongNames "advanced.long_names"
    AdvancedCaseColor "advanced.case_color"
    IdentityAddress "identity.address"
}

names! {
    /// A screen of another area that a row leads to.
    Beyond
    Connection "connection"
    Find "find"
    Look "look"
    InfraredOptions "infrared.options"
    SubghzRadio "subghz.radio"
    PinsModules "pins.modules"
    Update "update"
    Diagnostics "diagnostics"
    FilesOptions "files.options"
    Favorites "home.edit.favorites"
    Menu "home.edit.menu"
    Arrows "home.edit.arrows"
}

impl Beyond {
    const fn words(self) -> Word {
        match self {
            Self::Connection => CONNECTION,
            Self::Find => FIND_FLIPPER,
            Self::Look => LOOK,
            Self::InfraredOptions => REMOTES,
            Self::SubghzRadio => SUB_GHZ,
            Self::PinsModules => PINS,
            Self::Update => UPDATE,
            Self::Diagnostics => DEVELOPER,
            Self::FilesOptions => FILE_LIST,
            Self::Favorites => FAVORITES,
            Self::Menu => MENU,
            Self::Arrows => ARROWS,
        }
    }
}

/// One row, whatever it says right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Item {
    Open(Page),
    /// A screen of another area, which this device may not have.
    Area(Beyond),
    /// A setting of the device, by its name. OK, Left and Right change it.
    Set(Named),
    /// The same, and no program may change it.
    Person(Named),
    Favorite,
    Language(Language),
    Time,
    Date,
    Save,
    Day,
    Month,
    Year,
    Weekday,
    Alarm(u8),
    NewAlarm,
    AlarmTime,
    AlarmOn,
    Repeats,
    DeleteAlarm,
    On(u8),
    Charge,
    Restart,
    TurnOff,
    NoCard,
    ReadingCard,
    NotRead,
    UseCard,
    FreeSpace,
    TakeOut,
    Speed,
    NewNames,
    Format,
    RealName,
    TypeName,
    Recovery,
    Reset,
    Wipe,
    About,
    Passcode,
    NewPasscode,
    RemovePasscode,
    LockKeys,
    LockAndTurnOff,
    Steps(u8),
    Level,
    Points,
    Anger,
}

/// Names of settings that more than one place here asks for.
const CONTRAST: &str = "display.contrast";
const KEYS_VIBRATE: &str = "vibration.keys";
const ANGRIER_AFTER: &str = "dolphin.angrier_after";
const LOCK_SECONDS: &str = "lock_shows.seconds";
const LOCK_MOTION: &str = "lock_shows.motion";
const DATE_ORDER: &str = "clock.date";
const VIBRATION: &str = "vibration.on";

impl Page {
    /// Those that open by name.
    const ENTRIES: [Self; 18] = [
        Self::Lock,
        Self::LockShows,
        Self::Home,
        Self::Card,
        Self::Clock,
        Self::FirstClock,
        Self::Alarms,
        Self::Display,
        Self::Battery,
        Self::Off,
        Self::Line,
        Self::Dolphin,
        Self::Sound,
        Self::Signals,
        Self::Advanced,
        Self::Name,
        Self::Language,
        Self::Index,
    ];

    pub fn of(entry: &str) -> Option<Self> {
        Self::ENTRIES.into_iter().find(|page| page.name() == entry)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Index => "",
            Self::Lock => "lock",
            Self::LockShows => "lock.shows",
            Self::Passcode => "lock.passcode",
            Self::Length => "lock.passcode.length",
            Self::Home => "home",
            Self::Card => "card",
            Self::Clock => "clock",
            Self::FirstClock => "clock.first",
            Self::Date => "clock.date",
            Self::Alarms => "alarms",
            Self::Alarm => "alarm",
            Self::Days => "alarm.days",
            Self::Display => "display",
            Self::Battery => "battery",
            Self::Off => "battery.off",
            Self::Line => "line",
            Self::Dolphin => "dolphin",
            Self::Sound => "sound",
            Self::Signals => "signals",
            Self::Advanced => "advanced",
            Self::Name => "name",
            Self::Language => "language",
        }
    }

    /// The same, for whoever opens it from anywhere.
    pub fn spot(self) -> &'static str {
        match self {
            Self::Index | Self::Date | Self::Alarm | Self::Days | Self::Passcode | Self::Length => "settings",
            Self::Lock => "settings.lock",
            Self::LockShows => "settings.lock.shows",
            Self::Home => "settings.home",
            Self::Card => "settings.card",
            Self::Clock => "settings.clock",
            Self::FirstClock => "settings.clock.first",
            Self::Alarms => "settings.alarms",
            Self::Display => "settings.display",
            Self::Battery => "settings.battery",
            Self::Off => "settings.battery.off",
            Self::Line => "settings.line",
            Self::Dolphin => "settings.dolphin",
            Self::Sound => "settings.sound",
            Self::Signals => "settings.signals",
            Self::Advanced => "settings.advanced",
            Self::Name => "settings.name",
            Self::Language => "settings.language",
        }
    }

    pub const fn title(self) -> Word {
        match self {
            Self::Index => SETTINGS,
            Self::Lock => LOCK,
            Self::LockShows => WHAT_IT_SHOWS,
            Self::Passcode => PASSCODE,
            Self::Length => HOW_MANY_KEYS,
            Self::Home => HOME,
            Self::Card => CARD,
            Self::Clock => CLOCK,
            Self::FirstClock => DATE_AND_TIME,
            Self::Date => DATE,
            Self::Alarms => ALARMS,
            Self::Alarm => ALARM,
            Self::Days => REPEATS,
            Self::Display => DISPLAY,
            Self::Battery | Self::Off => BATTERY,
            Self::Line => TOP_BAR,
            Self::Dolphin => DOLPHIN,
            Self::Sound => SOUND,
            Self::Signals => SIGNALS_AND_PINS,
            Self::Advanced => ADVANCED,
            Self::Name => NAME,
            Self::Language => LANGUAGE,
        }
    }

    /// All rows that it can have.
    pub const fn items(self, order: DateOrder) -> &'static [Item] {
        match self {
            // What a person comes for most often is first.
            Self::Index => &[
                Item::Open(Self::Display),
                Item::Open(Self::Sound),
                Item::Open(Self::Lock),
                Item::Open(Self::Battery),
                Item::Open(Self::Clock),
                Item::Area(Beyond::Connection),
                Item::Open(Self::Card),
                Item::Open(Self::Home),
                Item::Area(Beyond::Look),
                Item::Open(Self::Language),
                Item::Area(Beyond::Update),
                Item::Area(Beyond::Find),
                Item::Open(Self::Signals),
                Item::Open(Self::Advanced),
                Item::About,
            ],
            Self::Signals => {
                &[Item::Area(Beyond::InfraredOptions), Item::Area(Beyond::SubghzRadio), Item::Area(Beyond::PinsModules)]
            }
            Self::Lock => &[
                Item::Passcode,
                Item::Set(Named::LockAfter),
                Item::Set(Named::LockAsks),
                Item::Set(Named::LockWaitsForLink),
                Item::Person(Named::LockAtStart),
                Item::Set(Named::LockTurnsOff),
                Item::Open(Self::LockShows),
                Item::Person(Named::LockUsb),
                Item::Person(Named::LockBluetooth),
                Item::Person(Named::LockEraseAfterTen),
                Item::LockKeys,
                Item::LockAndTurnOff,
            ],
            Self::LockShows => &[
                Item::Set(Named::LockShowsTime),
                Item::Set(Named::LockShowsSeconds),
                Item::Set(Named::LockShowsDate),
                Item::Set(Named::LockShowsLine),
                Item::Set(Named::LockShowsHint),
                Item::Set(Named::LockShowsDolphin),
                Item::Set(Named::LockShowsMotion),
                Item::Set(Named::LockShowsSlides),
            ],
            Self::Passcode => &[Item::NewPasscode, Item::RemovePasscode],
            Self::Length => &[
                Item::Steps(4),
                Item::Steps(5),
                Item::Steps(6),
                Item::Steps(7),
                Item::Steps(8),
                Item::Steps(9),
                Item::Steps(10),
            ],
            Self::Home => &[
                Item::Set(Named::HomeOpensOn),
                Item::Area(Beyond::Favorites),
                Item::Area(Beyond::Menu),
                Item::Area(Beyond::Arrows),
            ],
            Self::Card => &[
                Item::NoCard,
                Item::ReadingCard,
                Item::NotRead,
                Item::UseCard,
                Item::FreeSpace,
                Item::TakeOut,
                Item::Speed,
                Item::NewNames,
                Item::Area(Beyond::FilesOptions),
                Item::Format,
                Item::Favorite,
            ],
            Self::Clock => &[
                Item::Time,
                Item::Date,
                Item::Open(Self::Alarms),
                Item::Set(Named::ClockHours),
                Item::Set(Named::ClockMidnight),
                Item::Set(Named::ClockDate),
                Item::Favorite,
            ],
            Self::FirstClock => &[Item::Time, Item::Date, Item::Save],
            Self::Date => match order {
                DateOrder::DayFirst => &[Item::Day, Item::Month, Item::Year, Item::Weekday],
                DateOrder::MonthFirst => &[Item::Month, Item::Day, Item::Year, Item::Weekday],
                DateOrder::YearFirst => &[Item::Year, Item::Month, Item::Day, Item::Weekday],
            },
            Self::Alarms => &[
                Item::Alarm(0),
                Item::Alarm(1),
                Item::Alarm(2),
                Item::Alarm(3),
                Item::Alarm(4),
                Item::Alarm(5),
                Item::Alarm(6),
                Item::Alarm(7),
                Item::NewAlarm,
            ],
            Self::Alarm => &[Item::AlarmTime, Item::AlarmOn, Item::Repeats, Item::DeleteAlarm],
            Self::Days => &[Item::On(0), Item::On(1), Item::On(2), Item::On(3), Item::On(4), Item::On(5), Item::On(6)],
            Self::Display => &[
                Item::Set(Named::DisplayStaysLit),
                Item::Set(Named::DeviceGrip),
                Item::Set(Named::DisplayDark),
                Item::Set(Named::DisplayLight),
                Item::Set(Named::DisplayContrast),
                Item::Set(Named::DisplayStatusLight),
                Item::Set(Named::DisplayMotion),
                Item::Favorite,
            ],
            Self::Battery | Self::Off => &[
                Item::Charge,
                Item::Set(Named::PowerOffAfter),
                Item::Set(Named::PowerChargeUpTo),
                Item::Restart,
                Item::TurnOff,
                Item::Favorite,
            ],
            Self::Line => &[
                Item::Set(Named::LineBattery),
                Item::Set(Named::LineClock),
                Item::Set(Named::LineMarks),
                Item::Set(Named::LineFrame),
                Item::Set(Named::LineDarkBand),
            ],
            Self::Dolphin => &[
                Item::Level,
                Item::Points,
                Item::Anger,
                Item::Set(Named::DolphinAngrierAfter),
                Item::Set(Named::DolphinAlwaysHappy),
            ],
            Self::Sound => &[
                Item::Set(Named::DeviceSound),
                Item::Set(Named::SpeakerVolume),
                Item::Set(Named::SpeakerKeys),
                Item::Set(Named::VibrationOn),
                Item::Set(Named::VibrationTicks),
                Item::Set(Named::VibrationKeys),
                Item::Set(Named::VibrationWhen),
                Item::Favorite,
            ],
            Self::Advanced => &[
                Item::Open(Self::Name),
                Item::Person(Named::ModsSend),
                Item::Set(Named::AdvancedUnits),
                Item::Set(Named::AdvancedLongNames),
                Item::Set(Named::AdvancedCaseColor),
                Item::Recovery,
                Item::Area(Beyond::Diagnostics),
                Item::Reset,
                Item::Wipe,
                Item::Favorite,
            ],
            Self::Name => &[Item::RealName, Item::TypeName, Item::Set(Named::IdentityAddress)],
            Self::Language => &[Item::Language(Language::English), Item::Language(Language::Portuguese)],
        }
    }

    /// The row that it opens on.
    pub fn first(self, settings: &Device) -> Item {
        match self {
            Self::Language => Item::Language(settings.language),
            Self::Off => Item::TurnOff,
            Self::Name => Item::TypeName,
            Self::Length => Item::Steps(6),
            _ => self.items(settings.clock.date)[0],
        }
    }

    /// The favorite that leads here.
    pub fn target(self) -> Target {
        Target::Place(Text::of(self.spot()))
    }
}

/// What decides which rows are there.
pub(crate) struct Seen<'a> {
    pub settings: &'a Device,
    pub known: &'a Known,
    pub alarms: &'a Alarms,
    pub has: &'a dyn Fn(&str) -> bool,
}

impl Seen<'_> {
    pub fn rows(&self, page: Page) -> impl Iterator<Item = Item> + '_ {
        page.items(self.settings.clock.date).iter().copied().filter(|item| self.has(*item))
    }

    /// Where a row is by now, or the one that took its place, and what is there.
    pub fn find(&self, page: Page, wanted: Item) -> (usize, Item) {
        let all = page.items(self.settings.clock.date).iter().copied();
        let before = all.take_while(|item| *item != wanted).filter(|item| self.has(*item)).count();
        let at = before.min(self.rows(page).count().saturating_sub(1));
        (at, self.rows(page).nth(at).unwrap_or(wanted))
    }

    fn has(&self, item: Item) -> bool {
        let settings = self.settings;
        let has_code = settings.code.is_some();
        let card = self.known.card.as_ref();
        match item {
            Item::Area(area) => (self.has)(area.name()),
            Item::Open(Page::Signals) => self.rows(Page::Signals).next().is_some(),
            Item::Set(Named::DeviceSound) => settings.sound.is_some(),
            Item::Set(Named::VibrationWhen) => settings.vibration.keys.get() > 0,
            Item::Set(Named::VibrationTicks) => settings.vibration.on,
            Item::Set(Named::ClockMidnight) => settings.clock.hours == Hours::H12,
            Item::Set(Named::IdentityAddress) => settings.identity.name.get().is_some(),
            // Without a passcode there is nothing that it would do without.
            Item::Set(Named::LockAsks | Named::LockTurnsOff)
            | Item::Person(Named::LockAtStart)
            | Item::Person(Named::LockEraseAfterTen)
            | Item::LockKeys
            | Item::LockAndTurnOff => has_code,
            Item::Alarm(at) => usize::from(at) < self.alarms.count(),
            Item::NewAlarm => (1..Alarms::MOST).contains(&self.alarms.count()),
            Item::NoCard => matches!(card, Some(CardIs::None)),
            Item::ReadingCard => matches!(card, None | Some(CardIs::Starting)),
            Item::NotRead => matches!(card, Some(CardIs::NotRead)),
            Item::UseCard => matches!(card, Some(CardIs::Released { .. })),
            Item::FreeSpace | Item::TakeOut | Item::Speed | Item::Format => matches!(card, Some(CardIs::InUse(_))),
            _ => true,
        }
    }
}

/// Goes so many values on, or back. A choice goes round and a number stops at its ends.
pub(crate) fn change(settings: &mut Device, name: &str, steps: i32) {
    let mut next = Text::<LONGEST>::default();
    settings.find(name, &mut |setting| {
        next = match setting.kind {
            Kind::Switch => Text::of(if setting.now == "on" { "off" } else { "on" }),
            Kind::Choice(give) => {
                let count = (0..).map_while(give).count() as i32;
                let now = (0..).map_while(give).position(|(key, _)| key == setting.now).unwrap_or(0) as i32;
                Text::of(give((now + steps).rem_euclid(count.max(1)) as usize).map_or(setting.now, |(key, _)| key))
            }
            Kind::Number { least, most, step } => {
                let now: i32 = setting.now.parse().unwrap_or(least);
                Text::from_format(format_args!("{}", (now + steps * step).clamp(least, most)))
            }
            // These are typed on a screen of their own.
            Kind::Text { .. } | Kind::Color => Text::of(setting.now),
        };
    });
    let changed = settings.set(name, Some(next.as_str()), By::Person);
    debug_assert!(changed.is_ok(), "there is no {name}, or it cannot be {next:?}");
}

pub(crate) fn is_number(settings: &Device, name: &str) -> bool {
    let mut is_number = false;
    settings.find(name, &mut |setting| is_number = matches!(setting.kind, Kind::Number { .. }));
    is_number
}

fn number(name: &str, now: i32, off: &str, language: Language) -> Short {
    match name {
        CONTRAST if now < 0 => short!("−{}", now.unsigned_abs()),
        CONTRAST if now > 0 => short!("+{now}"),
        CONTRAST => short!("0"),
        KEYS_VIBRATE if now > 0 => short!("{now} {} 9", OF.of(language)),
        _ if now == 0 => Short::of(off),
        _ => say::percent(now),
    }
}

/// The four ways to call a new file, each as the name that it makes.
const WAYS_TO_NAME: [(NamesBy, bool, Word); 4] = [
    (NamesBy::Date, true, WORD_AND_DATE),
    (NamesBy::Date, false, DATE_AND_WORD),
    (NamesBy::Words, true, WORD_AND_WORDS),
    (NamesBy::Words, false, WORDS_AND_WORD),
];

fn new_names(settings: &Device) -> usize {
    let now = (settings.names.by, settings.names.word_first);
    WAYS_TO_NAME.iter().position(|(by, word_first, _)| (*by, *word_first) == now).unwrap_or(0)
}

pub(crate) fn change_new_names(settings: &mut Device, steps: i32) {
    let next = (new_names(settings) as i32 + steps).rem_euclid(WAYS_TO_NAME.len() as i32) as usize;
    (settings.names.by, settings.names.word_first, _) = WAYS_TO_NAME[next];
}

/// What tells the pages apart in the list of them. All else here has none, because its value needs the room.
const fn icon(item: Item) -> Option<Icon> {
    Some(match item {
        Item::Open(Page::Display) => Icon::Light,
        Item::Open(Page::Sound) => Icon::Sound,
        Item::Open(Page::Lock) => Icon::Lock,
        Item::Open(Page::Battery) => Icon::Battery,
        Item::Open(Page::Clock) => Icon::Clock,
        Item::Open(Page::Card) => Icon::SdCard,
        Item::Open(Page::Home) => Icon::House,
        Item::Open(Page::Language) => Icon::Globe,
        Item::Open(Page::Signals) => Icon::Radio,
        Item::Open(Page::Advanced) => Icon::Tools,
        Item::About => Icon::Info,
        Item::Area(Beyond::Connection) => Icon::Devices,
        Item::Area(Beyond::Look) => Icon::Eye,
        Item::Area(Beyond::Update) => Icon::Update,
        Item::Area(Beyond::Find) => Icon::Fob,
        _ => return None,
    })
}

/// What a row is called while the device is held upright and it is not the selected one, which has room for all of its
/// name. Each of these is whole and has the word that tells it from the rows beside it.
fn short_name(item: Item) -> Option<Word> {
    Some(match item {
        Item::Area(Beyond::FilesOptions) => FILE_LIST_SHORT,
        Item::Area(Beyond::Find) => FIND,
        Item::Open(Page::Signals) => SIGNALS,
        Item::Favorite => FAVORITE,
        Item::Set(Named::DisplayStaysLit) => LIT,
        Item::Set(Named::DisplayLight) => LIGHT,
        Item::Set(Named::DisplayStatusLight) => STATUS,
        Item::Set(Named::PowerOffAfter) => OFF_BY_ITSELF,
        Item::Set(Named::PowerChargeUpTo) => UP_TO,
        Item::Set(Named::LockAfter) => AFTER,
        Item::Set(Named::AdvancedUnits) => UNITS,
        Item::Set(Named::AdvancedLongNames) => NAMES,
        Item::Set(Named::AdvancedCaseColor) => CASE,
        Item::Set(Named::ClockDate) => ORDER,
        Item::Set(Named::VibrationKeys) => KEYS,
        Item::Person(Named::ModsSend) => MODS,
        Item::Recovery => RECOVERY_SHORT,
        Item::Reset => RESET_SHORT,
        Item::Set(Named::LockAsks) => ASK_FOR_IT,
        Item::Set(Named::LockWaitsForLink) => STAY_OPEN,
        Item::Person(Named::LockAtStart) => AT_START,
        Item::Set(Named::LockTurnsOff) => TURN_OFF,
        Item::Open(Page::LockShows) => SHOWS,
        Item::Person(Named::LockUsb) => USB,
        Item::Person(Named::LockBluetooth) => BLUETOOTH,
        Item::Person(Named::LockEraseAfterTen) => TEN_WRONG,
        Item::LockKeys => KEYS_ONLY,
        Item::LockAndTurnOff => AND_TURN_OFF,
        Item::Set(Named::LockShowsLine) => TOP_BAR_SHORT,
        Item::Set(Named::LockShowsHint) => HINT,
        Item::Set(Named::LockShowsDolphin) => DOLPHIN,
        Item::Set(Named::LockShowsMotion) => IT_MOVES,
        Item::Set(Named::LockShowsSlides) => COVER,
        Item::Set(Named::LineDarkBand) => BAND,
        Item::Set(Named::DolphinAngrierAfter) => ANGRIER,
        Item::Set(Named::DolphinAlwaysHappy) => HAPPY,
        _ => return None,
    })
}

/// The same for the value of a setting, by its key.
fn short_value(name: &str, value: &str) -> Option<Word> {
    Some(match (name, value) {
        ("mods.send", "each_time") => ASKS,
        ("mods.send", "once") => ONCE_SHORT,
        ("advanced.long_names", "line_by_line") => LINES,
        ("advanced.long_names", "go_around") => ROUND,
        ("advanced.long_names", "to_and_fro") => SWAY,
        ("advanced.units", "metric") => CELSIUS,
        ("advanced.units", "imperial") => FAHRENHEIT,
        // Only the order is told.
        (DATE_ORDER, "day_first") => DAY_FIRST,
        (DATE_ORDER, "month_first") => MONTH_FIRST,
        (DATE_ORDER, "year_first") => YEAR_FIRST,
        _ => return None,
    })
}

/// Why something of a page did not work, in the place of what its row says.
pub(crate) type Note<'a> = Option<&'a Words>;

/// What OK does on a row.
#[derive(Clone, Copy)]
enum Does {
    Nothing,
    Press(Word),
    /// It changes the clock of the device, or the card.
    Writes(Word),
    Hold(Word),
    /// The name of the row is the action itself.
    This,
    ThisWrites,
    ThisHeld,
}

const OPENS: Does = Does::Press(OPEN);
const CHANGES: Does = Does::Press(CHANGE);
const SETS: Does = Does::Writes(CHANGE);

/// What is at the end of a row. "It" is the text that was just written.
enum Says<'a> {
    Nothing,
    Text(Label<'a>),
    It,
    /// The same, for what changes by itself.
    News,
    /// The same, for what Left and Right change.
    Number,
    Choice(&'a str),
    Switch(bool),
    Chosen(bool),
    More,
}

/// All that a row can say.
pub(crate) struct Rows<'a> {
    pub sight: &'a Sight<'a, NoOptions>,
    pub known: &'a Known,
    pub alarms: &'a Alarms,
    pub page: Page,
    /// The one that is open.
    pub alarm: usize,
    /// For the row that is selected.
    pub note: Note<'a>,
    /// See [`short_name`] and [`short_value`].
    pub is_short: bool,
}

impl Rows<'_> {
    fn is_favorite(&self) -> bool {
        self.sight.favorites.row(&self.page.target()).is_some()
    }

    fn off(&self) -> &'static str {
        self.sight.say(if self.is_short { OFF_SHORT } else { OFF })
    }

    /// What the device is called.
    pub fn name(&self) -> &str {
        name(self.sight.settings, self.known)
    }

    pub fn show(&self, item: Item, show: &mut dyn FnMut(Row<'_>)) {
        let (settings, language) = (self.sight.settings, self.sight.language());
        let say = |words| self.sight.say(words);
        let now = self.known.now;
        // Each item only says what is its own. The row is made in one place, because a copy of that for each item takes
        // KBs.
        let mut name: Option<Label<'_>> = None;
        let mut text = Short::of(NOTHING);
        let again;
        let (words, does, says) = match item {
            Item::Set(name) | Item::Person(name) => {
                return self.show_setting(name.name(), &mut |row| self.finish(item, row, show));
            }
            // Held upright, beside its icon, the name of the language has no room.
            Item::Open(Page::Language) if self.is_short => (LANGUAGE, OPENS, Says::Nothing),
            Item::Open(Page::Language) => (LANGUAGE, OPENS, Says::Text(language.name().into())),
            Item::Open(Page::Name) => (NAME, OPENS, Says::Text(Name(self.name()).into())),
            Item::Open(Page::Alarms) => {
                let next = say::next_alarm(self.alarms, now).map(say::rings_at);
                text = next.map_or(Short::of(say(NONE)), |(hour, minute)| say::time(hour, minute, &settings.clock));
                (ALARMS, OPENS, Says::It)
            }
            Item::Open(page) => (page.title(), OPENS, Says::More),
            Item::About => (ABOUT, OPENS, Says::More),
            Item::Area(area) => (area.words(), OPENS, Says::More),
            Item::Favorite => (IN_FAVORITES, CHANGES, Says::Switch(self.is_favorite())),
            Item::Language(one) => {
                name = Some(one.name().into());
                (LANGUAGE, Does::Press(USE), Says::Chosen(one == language))
            }
            Item::Time => {
                if let Some(now) = now {
                    text = say::time(now.hour, now.minute, &settings.clock);
                }
                (TIME, OPENS, Says::News)
            }
            Item::Date => {
                if let Some(now) = now {
                    let date = if self.is_short { say::day_and_month } else { say::date };
                    text = date(now, settings.clock.date);
                }
                (DATE, OPENS, Says::News)
            }
            Item::Save => (SAVE, Does::This, Says::Nothing),
            Item::Day | Item::Year => {
                if let Some(now) = now {
                    text = short!("{}", if item == Item::Day { now.day.into() } else { now.year });
                }
                (if item == Item::Day { DAY } else { YEAR }, SETS, Says::Number)
            }
            Item::Month => (MONTH, SETS, Says::Choice(now.map_or(NOTHING, |now| say(say::month(now.month))))),
            Item::Weekday => {
                let day = now.map_or(NOTHING, |now| say(say::DAYS[say::weekday(now)]));
                (IT_IS_A, Does::Nothing, Says::Text(day.into()))
            }
            Item::Alarm(at) => {
                let Some(alarm) = self.alarms.get(at.into()) else { return };
                text = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                name = Some(text.as_str().into());
                let when = match alarm.again() {
                    Some((hour, minute)) => {
                        again = short!("{} {}", say(RINGS), say::time(hour, minute, &settings.clock).as_str());
                        again.as_str()
                    }
                    None if !alarm.is_on => self.off(),
                    None if self.is_short => say(say::repeats_shortly(alarm.days)),
                    None => say(say::repeats(alarm.days).0),
                };
                (ALARM, OPENS, Says::Text(when.into()))
            }
            // At the foot its whole name has no room.
            Item::NewAlarm => (NEW_ALARM, Does::Press(CREATE), Says::Nothing),
            Item::AlarmTime | Item::AlarmOn | Item::Repeats => {
                let Some(alarm) = self.alarms.get(self.alarm) else { return };
                match item {
                    Item::AlarmTime => {
                        text = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                        (TIME, OPENS, Says::It)
                    }
                    Item::AlarmOn => (IS_ON, CHANGES, Says::Switch(alarm.is_on)),
                    _ => (REPEATS, OPENS, Says::Choice(say(say::repeats(alarm.days).0))),
                }
            }
            Item::On(day) => {
                let is_on = self.alarms.get(self.alarm).is_some_and(|alarm| alarm.days.has(day.into()));
                (say::DAYS[usize::from(day)], CHANGES, Says::Switch(is_on))
            }
            Item::DeleteAlarm => (DELETE, Does::This, Says::Nothing),
            Item::Charge => {
                if let Some(power) = self.known.power.flatten() {
                    text = say::percent(power.percent.into());
                }
                (CHARGE, OPENS, Says::News)
            }
            Item::Restart => (RESTART, Does::ThisHeld, Says::Nothing),
            Item::TurnOff => (TURN_OFF, Does::ThisHeld, Says::Nothing),
            Item::NoCard => (CARD_MISSING, Does::Nothing, Says::Text(say(PUT_ONE_IN).into())),
            Item::ReadingCard => (READS, Does::Nothing, Says::Text("".into())),
            Item::NotRead => (NOT_READ, OPENS, Says::Text(say(FORMAT_IT).into())),
            Item::UseCard => (USE_IT, Does::ThisWrites, Says::Nothing),
            Item::FreeSpace => {
                if let Some(CardIs::InUse(card)) = &self.known.card {
                    text = say::size(card.free_kilobytes, language);
                }
                (FREE_SPACE, OPENS, Says::News)
            }
            Item::TakeOut => (TAKE_IT_OUT, Does::ThisWrites, Says::Nothing),
            // It writes a file.
            Item::Speed => (SPEED, Does::Writes(MEASURE), Says::Nothing),
            // Upright, a whole name has no room beside it.
            Item::NewNames if self.is_short => (NEW_NAMES, CHANGES, Says::Nothing),
            Item::NewNames => (NEW_NAMES, CHANGES, Says::Choice(say(WAYS_TO_NAME[new_names(settings)].2))),
            Item::Format => (FORMAT, Does::This, Says::Nothing),
            Item::RealName => {
                name = Some(Name(self.known.facts.as_ref().map_or(FLIPPER, |facts| facts.name.as_str())).into());
                (NAME, Does::Press(USE), Says::Chosen(settings.identity.name.get().is_none()))
            }
            Item::TypeName => {
                let typed = settings.identity.name.get().map_or(Says::Nothing, |name| Says::Text(Name(name).into()));
                (ANOTHER_NAME, OPENS, typed)
            }
            Item::Recovery => (RECOVERY, OPENS, Says::Nothing),
            // At the foot its whole name has no room.
            Item::Reset => (RESET, Does::Press(RESET_SHORT), Says::Nothing),
            Item::Wipe => (DELETE_ALL, Does::This, Says::Nothing),
            Item::Passcode if settings.code.is_some() => (PASSCODE, OPENS, Says::More),
            Item::Passcode => (PASSCODE, OPENS, Says::Text(say(if self.is_short { NO } else { NONE }).into())),
            Item::NewPasscode => (NEW_PASSCODE, OPENS, Says::Nothing),
            Item::RemovePasscode => (REMOVE, Does::This, Says::Nothing),
            Item::LockKeys => (LOCK_THE_KEYS_ONLY, Does::Press(LOCK_IT), Says::Nothing),
            Item::LockAndTurnOff => (LOCK_AND_TURN_OFF, Does::Hold(TURN_OFF), Says::Nothing),
            Item::Steps(count) => {
                text = short!("{count}");
                name = Some(text.as_str().into());
                let is_weak = usize::from(count) == oxiflipper_ui::Code::SHORTEST;
                (PASSCODE, Does::Press(NEXT), if is_weak { Says::Text(say(WEAK).into()) } else { Says::Nothing })
            }
            Item::Level => {
                text = short!("{}", self.sight.home().dolphin.level());
                (LEVEL, Does::Nothing, Says::Number)
            }
            Item::Points => {
                text = short!("{}", self.sight.home().dolphin.points());
                (POINTS, OPENS, Says::It)
            }
            Item::Anger => {
                let dolphin = &self.sight.home().dolphin;
                let mood = match dolphin.mood() {
                    Mood::Happy => IS_HAPPY,
                    Mood::Calm => CALM,
                    Mood::Angry => ANGRY,
                };
                // The number too, because not every step is another mood.
                text = short!("{}, {}", say(mood), dolphin.anger());
                (MOOD, Does::Nothing, if settings.dolphin.always_happy { Says::It } else { Says::Number })
            }
        };
        let words = say(words);
        let name = name.unwrap_or(words.into());
        let row = match does {
            Does::Nothing => Row::fact(name, ""),
            Does::Press(press) => Row::new(name, Action::press(say(press))),
            Does::Writes(press) => Row::new(name, Action::press(say(press)).commits()),
            Does::Hold(hold) => Row::new(name, Action::hold(say(hold))),
            Does::This => Row::of(Action::press(words)),
            Does::ThisWrites => Row::of(Action::press(words).commits()),
            Does::ThisHeld => Row::of(Action::hold(words)),
        };
        let text: Label<'_> = text.as_str().into();
        let detail = match says {
            Says::Nothing => Detail::None,
            Says::Text(text) => Detail::Text(text),
            Says::It => Detail::Text(text),
            Says::News => Detail::News(text),
            Says::Number => Detail::Choice(text),
            Says::Choice(words) => Detail::Choice(words.into()),
            Says::Switch(is_on) => Detail::Switch(is_on),
            Says::Chosen(is_it) => Detail::Chosen(is_it),
            Says::More => Detail::More,
        };
        self.finish(item, row.detail(detail), show);
    }

    /// Gives it, with the note when there is one, and with the short name where the whole one has no room.
    fn finish(&self, item: Item, mut row: Row<'_>, show: &mut dyn FnMut(Row<'_>)) {
        if let Some(short) = short_name(item).filter(|_| self.is_short) {
            row.name = self.sight.say(short).into();
        }
        // Each row of such a list opens another one, so nothing has to say so.
        if let Some(icon) = icon(item) {
            row = row.icon(icon);
            row.detail = if let Detail::More = row.detail { Detail::None } else { row.detail };
        }
        match self.note {
            Some(note) => show(row.detail(Detail::Text(note.of(self.sight.language()).into()))),
            None => show(row),
        }
    }

    fn show_setting(&self, name: &str, show: &mut dyn FnMut(Row<'_>)) {
        let (settings, language) = (self.sight.settings, self.sight.language());
        let is_idle = is_idle(settings, name);
        settings.find(name, &mut |setting| {
            let words = setting.words.of(language);
            let change = Row::new(words, Action::press(self.sight.say(CHANGE)));
            match setting.kind {
                Kind::Switch if name == VIBRATION && is_idle => {
                    show(Row::fact(words, self.sight.say(PIN_IN_USE)));
                }
                Kind::Switch if is_idle => show(Row::fact(words, self.off())),
                Kind::Switch => show(change.detail(Detail::Switch(setting.now == "on"))),
                Kind::Choice(give) => {
                    let value = (0..).map_while(give).find(|(key, _)| *key == setting.now);
                    let value = value.map_or(setting.now, |(_, words)| words.of(language));
                    // The order of a date is read best on a real one.
                    let today = self.known.now.filter(|_| name == DATE_ORDER);
                    let today = today.map(|now| say::date(now, settings.clock.date));
                    let value = today.as_ref().map_or(value, Short::as_str);
                    let short = short_value(name, setting.now).filter(|_| self.is_short);
                    let value = short.map_or(value, |words| words.of(language));
                    show(if is_idle { Row::fact(words, value) } else { change.detail(Detail::Choice(value.into())) });
                }
                Kind::Number { .. } => {
                    let value = number(name, setting.now.parse().unwrap_or(0), self.off(), language);
                    // OK does nothing with it, because there is no next one to go to.
                    let row = Row::fact(words, if is_idle { value.as_str() } else { "" });
                    show(if is_idle { row } else { row.detail(Detail::Choice(value.as_str().into())) });
                }
                Kind::Text { .. } | Kind::Color => show(Row::fact(words, Name(setting.now))),
            }
        });
    }
}

/// Another setting takes away what this one does, so it can be read and not be changed.
pub(crate) fn is_idle(settings: &Device, name: &str) -> bool {
    match name {
        LOCK_SECONDS => !settings.lock_shows.time,
        LOCK_MOTION => !settings.lock_shows.dolphin,
        ANGRIER_AFTER => settings.dolphin.always_happy,
        // The color light hangs on the pin of the motor.
        VIBRATION => settings.look.has_color,
        _ => false,
    }
}

const FLIPPER: &str = "Flipper";

/// What the device is called: as the person did, or as it was made.
pub(crate) fn name<'a>(settings: &'a Device, known: &'a Known) -> &'a str {
    let real = known.facts.as_ref().map_or(FLIPPER, |facts| facts.name.as_str());
    settings.identity.name.get().unwrap_or(real)
}

pub(crate) fn change_level(dolphin: &mut Dolphin, steps: i32) {
    let level = i32::from(dolphin.level()) + steps;
    dolphin.set_level(level.clamp(1, Dolphin::LEVELS.into()) as u8);
}

pub(crate) fn change_anger(dolphin: &mut Dolphin, steps: i32) {
    let anger = i32::from(dolphin.anger()) + steps;
    dolphin.set_anger(anger.clamp(0, Dolphin::ANGRIEST.into()) as u8);
}
