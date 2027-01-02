// SPDX-License-Identifier: GPL-3.0-only

//! The settings that are of the device and not of one area, because several areas or the shell go by them. Each group is
//! one definition, as those of an area are: a new setting is a line here, and then the page, a program and the file have
//! it.

use oxiflipper_design::{Key, Motion, Turn};
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_stays::Stays;

use crate::{
    choice, groups,
    lock::{Code, Tries},
    options,
    options::{Counts, Described, Kind, NOT_HERE, Number, Numbers, Options, Page, Row, Table, Value, Words},
    words::{self, Both, Language, common},
};

/// Makes enums whose values are a [`Choice`]: the key and the words of each.
macro_rules! choices {
    ($($(#[$note:meta])* $name:ident { $($(#[$about:meta])* $one:ident = $key:literal $words:expr,)* })*) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, $crate::Stays)]
        #[stays($crate::Stays)]
        pub enum $name {
            $($(#[$about])* $one,)*
        }

        $crate::choice!($name { $($one = $key $words,)* });
    )*};
}

mod alarms;
mod look;
mod pages;

pub use alarms::{Alarm, Alarms, Days};
pub use look::{Every, Look, Menu, NextOne, Rainbow};
pub use pages::{
    Advanced, AngrierAfter, CaseColor, Clock, DateOrder, Dolphin, Home, HomeRows, Hours, Identity, KEYS_VIBRATE,
    KeysWhen, LockShows, LongNames, Midnight, Names, NamesBy, OffAfter, OpensOn, OwnName, Power, StatusLine, StaysLit,
    Units, Vibration,
};

/// All of them, and what is kept with them and is no setting that somebody may read.
pub struct Settings {
    pub language: Language,
    pub turn: Turn,
    /// It was last used sideways with the keys on the left, to go back to that from portrait. It is saved with the
    /// others, so that a restart in portrait does not forget the hand.
    pub is_left_handed: bool,
    /// `None` on a device that makes none.
    pub sound: Option<bool>,
    /// Whoever keeps the settings keeps this apart from them: it is in no file, and no program reads it.
    pub code: Option<Code>,
    /// Kept with the passcode, and as little to be read.
    pub tries: Tries,
    /// Kept with it, too: the device was locked, so it is when it starts again.
    pub was_locked: bool,
    pub display: Display,
    pub speaker: Speaker,
    pub vibration: Vibration,
    pub clock: Clock,
    pub alarms: Alarms,
    pub power: Power,
    pub names: Names,
    pub identity: Identity,
    pub advanced: Advanced,
    pub lock: Lock,
    pub lock_shows: LockShows,
    pub line: StatusLine,
    pub dolphin: Dolphin,
    pub home: Home,
    pub home_rows: HomeRows,
    pub mods: Mods,
    pub connection: Connection,
    pub files: Files,
    pub system: System,
    pub log: Log,
    pub look: Look,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new(Language::English, Turn::Landscape)
    }
}

impl Settings {
    /// As the device comes, in this language and held this way.
    pub fn new(language: Language, turn: Turn) -> Self {
        Self {
            language,
            turn,
            is_left_handed: turn == Turn::LeftHanded,
            sound: None,
            code: None,
            tries: Tries::default(),
            was_locked: false,
            display: Display::default(),
            speaker: Speaker::default(),
            vibration: Vibration::default(),
            clock: Clock::default(),
            alarms: Alarms::default(),
            power: Power::default(),
            names: Names::default(),
            identity: Identity::default(),
            advanced: Advanced::default(),
            lock: Lock::default(),
            lock_shows: LockShows::default(),
            line: StatusLine::default(),
            dolphin: Dolphin::default(),
            home: Home::default(),
            home_rows: HomeRows::default(),
            mods: Mods::default(),
            connection: Connection::default(),
            files: Files::default(),
            system: System::default(),
            log: Log::default(),
            look: Look::default(),
        }
    }

    /// Holds the picture in the next way of all there are, or with Left in the one before.
    pub fn turn_with(&mut self, key: Key) {
        let step = if key == Key::Left { Turn::ALL.len() - 1 } else { 1 };
        self.turn = Turn::ALL[(self.turn as usize + step) % Turn::ALL.len()];
    }
}

options! {
    pub struct Display on "settings.display" {
        pub stays_lit: StaysLit = StaysLit::Seconds30 => Both("Stays lit", "Fica acesa"),
        /// In percent, while it is on. At 0 it is never on.
        pub light: Number<0, 100, 5> = Number::near(100) => words::DISPLAY_LIGHT,
        /// Black and white changed over.
        pub dark: bool = false => Both("Dark", "Escuro"),
        /// More is darker. It counts from the first picture on, and waits for no card.
        pub contrast: Number<-8, 8> = Number::near(0) => Both("Contrast", "Contraste"),
        /// The light that says something, in percent.
        pub status_light: Number<0, 100, 5> = Number::near(100) => Both("Status light", "Luz de aviso"),
        pub motion: Motion = Motion::Full => Both("Motion", "Movimento"),
    }
}

options! {
    pub struct Speaker on "settings.sound" {
        /// In percent.
        pub volume: Number<0, 100, 5> = Number::near(100) => words::VOLUME,
        /// A soft one for each key. Off at first: they come hundreds of times in a day.
        pub keys: bool = false => Both("Clicks", "Cliques"),
    }
}

options! {
    /// When it locks, and what works then.
    pub struct Lock on "settings.lock" {
        /// Without a key, and with nothing going on.
        pub after: LockAfter = LockAfter::Minute => LOCK_AFTER,
        /// When it locks by itself, and there is a passcode. Without this, that only keeps a pocket from pressing keys.
        pub asks: bool = true => Both("Ask for the passcode", "Pedir o código"),
        /// While a computer or a phone is connected and may act.
        pub waits_for_link: bool = false => Both("Stay open when linked", "Não bloquear conectado"),
        pub at_start: bool = true => @person Both("Starts locked", "Já liga bloqueado"),
        /// From the lock itself, without the passcode. It starts locked again.
        pub turns_off: bool = true => Both("Turn off while locked", "Desligar no bloqueio"),
        /// What a paired program asks for by name goes on and begins there. It never opens the lock.
        pub usb: bool = false => @person Both("USB while locked", "USB no bloqueio"),
        pub bluetooth: bool = false => @person Both("Bluetooth while locked", "Bluetooth no bloqueio"),
        /// All that is on the device and on the card, after ten wrong passcodes.
        pub erase_after_ten: bool = false => @person Both("Delete after 10 wrong", "Apagar após 10 erros"),
    }
}

impl Lock {
    /// Whether a paired program that came this way works while the device is locked: the `works_locked` of its session.
    pub const fn lets(&self, way: ActorWay) -> bool {
        match way {
            // The one on a computer has no cable of its own.
            ActorWay::Usb | ActorWay::Simulator => self.usb,
            ActorWay::Bluetooth => self.bluetooth,
            // Whoever comes through an app is let in for what goes on, and by nothing that was said before.
            ActorWay::Header | ActorWay::App => false,
        }
    }
}

options! {
    pub struct Mods on "settings.advanced" {
        pub send: ModsSend = ModsSend::EachTime => @person Both("Mods send", "Mods enviam"),
    }
}

options! {
    pub struct Connection on "connection" {
        pub bluetooth: bool = false => words::BLUETOOTH,
        /// For a program on the cable that cannot say who it is, such as qFlipper.
        pub by_cable: ByCable = ByCable::Ask => @person @next_connection Both("By cable", "Pelo cabo"),
    }
}

options! {
    /// How a list of files is shown, wherever there is one.
    pub struct Files on "files.options" {
        pub order: Order = Order::FoldersFirst => Both("Order", "Ordem"),
        /// What begins with a dot, and so what the system keeps in "/ext/.int" as well.
        pub hidden: bool = false => Both("Hidden", "Ocultos"),
        /// What the title of a folder says.
        pub path: PathShown = PathShown::Folder => Both("In the title", "No título"),
        /// How long what was opened from the favorites stays, in seconds. 0 is for good.
        pub closes_after: Number<0, 60> = Number::near(0) => Both("Favorite closes", "Favorito fecha"),
    }
}

options! {
    /// For whoever works on the device.
    pub struct System on "diagnostics" {
        /// The pins of the debugger work, also in sleep, and some screens say more.
        pub debug: bool = false => Both("Debug", "Depuração"),
        /// Without it the device only rests, for one that freezes in its deep sleep.
        pub deep_sleep: bool = true => Both("Deep sleep", "Sono profundo"),
        /// What the antenna of 125 kHz hears and what a played NFC card answers, also on pins 2 and 5, for an oscilloscope.
        /// Only in debug mode.
        pub signal_pins: bool = false => Both("Signal pins", "Pinos de sinal"),
        /// Whose memory is counted. Everything gets slower while it is.
        pub track_memory: TrackMemory = TrackMemory::None => Both("Track use", "Medir uso"),
    }
}

options! {
    pub struct Log on "diagnostics.log" {
        pub level: LogLevel = LogLevel::Default => Both("Level", "Nível"),
        /// Where a computer reads it, by their numbers.
        pub pins: LogPins = LogPins::Main => Both("Pins", "Pinos"),
        /// In bits a second.
        pub speed: LogSpeed = LogSpeed::B230400 => Both("Speed", "Velocidade"),
        pub colors: bool = true => Both("Colors", "Cores"),
        /// What each line begins with.
        pub time: LogTime = LogTime::SinceStart => Both("Time", "Hora"),
    }
}

/// How long without a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum LockAfter {
    Seconds10,
    Seconds15,
    Seconds30,
    Minute,
    Seconds90,
    Minutes2,
    Minutes5,
    Minutes10,
    Never,
}

impl LockAfter {
    pub const fn milliseconds(self) -> Option<u32> {
        Some(match self {
            Self::Seconds10 => 10_000,
            Self::Seconds15 => 15_000,
            Self::Seconds30 => 30_000,
            Self::Minute => 60_000,
            Self::Seconds90 => 90_000,
            Self::Minutes2 => 120_000,
            Self::Minutes5 => 300_000,
            Self::Minutes10 => 600_000,
            Self::Never => return None,
        })
    }
}

/// In every language.
const fn same(words: &'static str) -> Both {
    Both(words, words)
}

choice!(Motion {
    Full = "full" Both("Full", "Completo"),
    Less = "less" Both("Less", "Pouco"),
});

choice!(LockAfter {
    Seconds10 = "10s" same("10 s"),
    Seconds15 = "15s" same("15 s"),
    Seconds30 = "30s" same("30 s"),
    Minute = "1min" same("1 min"),
    Seconds90 = "90s" same("90 s"),
    Minutes2 = "2min" same("2 min"),
    Minutes5 = "5min" same("5 min"),
    Minutes10 = "10min" same("10 min"),
    Never = "never" common::NEVER,
});

/// How often a mod or a script asks before it sends, after the person started it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum ModsSend {
    EachTime,
    /// The first yes is for all that it sends until it is over, the device locks or Back stops it.
    Once,
}

choice!(ModsSend {
    EachTime = "each_time" Both("Ask each time", "Pede sempre"),
    Once = "once" Both("Ask once", "Pede 1 vez"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum ByCable {
    /// Each time that the cable goes in.
    Ask,
    Allow,
}

choice!(ByCable {
    Ask = "ask" Both("Ask first", "Pedir antes"),
    Allow = "allow" Both("Allow", "Permitir"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Order {
    FoldersFirst,
    ByName,
}

choice!(Order {
    FoldersFirst = "folders_first" Both("Folders first", "Pastas antes"),
    ByName = "by_name" Both("By name", "Por nome"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum PathShown {
    None,
    Folder,
    /// "n/cards".
    Short,
    Whole,
}

choice!(PathShown {
    None = "none" Both("Nothing", "Nada"),
    Folder = "folder" Both("Folder", "Pasta"),
    Short = "short" Both("Initials", "Iniciais"),
    Whole = "whole" Both("Path", "Caminho"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum TrackMemory {
    None,
    /// Of the app that is open.
    Main,
    /// And of the tasks that it started.
    Tree,
    All,
}

choice!(TrackMemory {
    None = "none" Both("None", "Nada"),
    Main = "main" Both("Main", "Principal"),
    Tree = "tree" Both("Tree", "Ele e filhas"),
    All = "all" Both("All", "Tudo"),
});

/// From nothing to everything, each with all before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum LogLevel {
    Default,
    None,
    Error,
    Warning,
    Info,
    Debug,
    Trace,
}

choice!(LogLevel {
    Default = "default" Both("Default", "Padrão"),
    None = "none" Both("None", "Nenhum"),
    Error = "error" Both("Error", "Erro"),
    Warning = "warning" Both("Warning", "Aviso"),
    Info = "info" Both("Info", "Info"),
    Debug = "debug" Both("Debug", "Depurar"),
    Trace = "trace" Both("Trace", "Tudo"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum LogPins {
    Main,
    Second,
    None,
}

choice!(LogPins {
    Main = "13_14" same("13, 14"),
    Second = "15_16" same("15, 16"),
    None = "none" Both("None", "Nenhum"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum LogSpeed {
    B9600,
    B38400,
    B57600,
    B115200,
    B230400,
    B460800,
    B921600,
    B1843200,
}

choice!(LogSpeed {
    B9600 = "9600" same("9600"),
    B38400 = "38400" same("38400"),
    B57600 = "57600" same("57600"),
    B115200 = "115200" same("115200"),
    B230400 = "230400" same("230400"),
    B460800 = "460800" same("460800"),
    B921600 = "921600" same("921600"),
    B1843200 = "1843200" same("1843200"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum LogTime {
    SinceStart,
    Date,
}

choice!(LogTime {
    SinceStart = "since_start" Both("Since start", "Ligado há"),
    Date = "date" Both("Date", "Data"),
});

pub const LOCK_AFTER: Both = Both("Lock after", "Bloquear em");

choice!(Language {
    English = "en" same(Language::English.name()),
    Portuguese = "pt-BR" same(Language::Portuguese.name()),
});

choice!(Turn {
    Landscape = "sideways" words::turn(Turn::Landscape),
    LeftHanded = "left_hand" words::turn(Turn::LeftHanded),
    Portrait = "upright" words::turn(Turn::Portrait),
});

/// What every screen is shown with.
impl Described for Settings {
    const TABLE: &'static Table = &Table {
        page: Page::Each(&["settings.language", "settings.display", "settings.display", "settings.sound"]),
        rows: &[
            of_device("language", &Language::KIND),
            of_device("grip", &Turn::KIND),
            of_device("left_handed", &Kind::Switch),
            of_device("sound", &Kind::Switch),
        ],
    };

    const WORDS: &'static [Words] = &[
        Words { of: words::LANGUAGE, values: <Language as Value>::WORDS },
        Words { of: words::GRIP, values: <Turn as Value>::WORDS },
        Words::of(words::turn(Turn::LeftHanded)),
        Words::of(words::SOUND),
    ];

    const NEW: &'static NewDevice = &NewDevice;
    type New = NewDevice;
}

const fn of_device(key: &'static str, kind: &'static Kind) -> Row {
    Row { key, kind, asks: None, counts: Counts::AtOnce }
}

/// By the places in [`Described::TABLE`].
impl Options for Settings {
    fn numbers(&self, into: &mut Numbers) {
        let sound = self.sound.map_or(NOT_HERE, i32::from);
        [into[0], into[1], into[2], into[3]] =
            [self.language.number(), self.turn.number(), self.is_left_handed.into(), sound];
    }

    fn take(&mut self, from: &Numbers) {
        self.language = Value::from_number(from[0]).unwrap_or(self.language);
        self.turn = Value::from_number(from[1]).unwrap_or(self.turn);
        self.is_left_handed = from[2] != 0;
        self.sound = self.sound.map(|_| from[3] != 0);
    }
}

/// What these are until somebody changes them.
pub struct NewDevice;

impl Options for NewDevice {
    fn numbers(&self, into: &mut Numbers) {
        [into[0], into[1], into[2], into[3]] = [Language::English.number(), Turn::Landscape.number(), 0, 1];
    }

    fn take(&mut self, _: &Numbers) {}
}

// The passcode is in none.
groups! {
    Settings own "device" {
        display speaker vibration clock alarms power names identity advanced lock lock_shows line dolphin home home_rows
        mods connection files system log look
    }
}
