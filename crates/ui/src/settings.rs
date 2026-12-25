// SPDX-License-Identifier: GPL-3.0-only

//! The settings that are of the device and not of one area, because several areas or the shell go by them. Each group is
//! one definition, as those of an area are: a new setting is a line here, and then the page, a program and the file have
//! it.

use oxiflipper_design::{Gauge, Key, Turn};

use crate::{
    lock::{Code, Tries},
    options,
    options::{Choice, Counts, Groups, Number, Options, Setting, Unset, Value, give, read},
    words::{self, Both, Language, common},
    work::By,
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
    pub lock: Lock,
    pub lock_shows: LockShows,
    pub line: StatusLine,
    pub home: Home,
    pub dolphin: Dolphin,
    pub mods: Mods,
    pub connection: Connection,
    pub files: Files,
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
            lock: Lock::default(),
            lock_shows: LockShows::default(),
            line: StatusLine::default(),
            home: Home::default(),
            dolphin: Dolphin::default(),
            mods: Mods::default(),
            connection: Connection::default(),
            files: Files::default(),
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
        /// In percent, while it is on. At 0 it is never on.
        pub light: Number<0, 100, 5> = Number::near(100) => words::DISPLAY_LIGHT,
        /// Black and white changed over.
        pub dark: bool = false => Both("Dark", "Escura"),
    }
}

options! {
    pub struct Speaker on "settings.sound" {
        /// In percent.
        pub volume: Number<0, 100, 5> = Number::near(100) => words::VOLUME,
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
        pub waits_for_link: bool = false => Both("Stay open when linked", "Aberto em conexão"),
        pub at_start: bool = true => @person Both("Locked at start", "Ligar bloqueado"),
        /// From the lock itself, without the passcode. It starts locked again.
        pub turn_off: bool = true => @person Both("Turn off while locked", "Desligar bloqueado"),
        /// A program that is paired can then use the device, and open it.
        pub usb: bool = false => @person Both("USB while locked", "USB bloqueado"),
        pub bluetooth: bool = false => @person Both("Bluetooth while locked", "Bluetooth bloqueado"),
        /// All that is on the device and on the card, after ten wrong passcodes.
        pub erase_after_ten: bool = false => @person Both("Delete after 10 wrong", "Apagar após 10 erros"),
    }
}

options! {
    /// What the lock shows to anyone.
    pub struct LockShows on "settings.lock.shows" {
        pub time: bool = true => Both("Time", "Hora"),
        pub seconds: bool = false => Both("Seconds", "Segundos"),
        pub date: bool = true => Both("Date", "Data"),
        pub line: bool = true => Both("Status line", "Linha de estado"),
        /// The keys do the same without the words.
        pub hint: bool = true => Both("How to open it", "Como abrir"),
    }
}

options! {
    /// The line at the top.
    pub struct StatusLine on "settings.line" {
        pub battery: Gauge = Gauge::Bar => Both("Battery", "Bateria"),
        pub clock: bool = true => Both("Clock", "Relógio"),
        /// That something waits is always there.
        pub marks: bool = true => Both("Marks", "Marcas"),
        pub frame: bool = false => Both("Frame", "Moldura"),
        pub band: bool = false => Both("Dark band", "Faixa escura"),
    }
}

options! {
    pub struct Home on "settings.home" {
        pub opens_on: OpensOn = OpensOn::Favorites => Both("Opens on", "Abre em"),
        /// How far the first start came. At its end it never comes back by itself.
        pub start: Number<0, 5> = Number::near(0) => Both("First start", "Primeiro início"),
        /// The person was told what the arrows do on the screen of the dolphin.
        pub knows_arrows: bool = false => Both("Arrows explained", "Setas explicadas"),
    }
}

options! {
    pub struct Dolphin on "settings.dolphin" {
        /// With nothing done for so long.
        pub angrier_after: AngrierAfter = AngrierAfter::Hours6 => Both("Angrier after", "Mais bravo após"),
        pub always_happy: bool = false => Both("Always happy", "Sempre feliz"),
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
        /// What begins with a dot.
        pub hidden: bool = false => Both("Hidden", "Ocultos"),
        /// The storage in the chip, as a row beside the card.
        pub internal: bool = false => Both("Internal", "Interna"),
        /// What the title of a folder says.
        pub path: PathShown = PathShown::Folder => Both("Path", "Caminho"),
        /// How long what was opened from the favorites stays, in seconds. 0 is for good.
        pub closes_after: Number<0, 60> = Number::near(0) => Both("Close after", "Fechar após"),
    }
}

/// How long without a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

/// Makes a [`Choice`] of an enum: the key and the words of each.
macro_rules! choice {
    ($name:ident { $($one:ident = $key:literal $words:expr,)* }) => {
        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$one),*];

            fn key(self) -> &'static str {
                match self {
                    $(Self::$one => $key,)*
                }
            }

            fn words(self) -> Both {
                match self {
                    $(Self::$one => $words,)*
                }
            }
        }
    };
}

/// In every language.
const fn same(words: &'static str) -> Both {
    Both(words, words)
}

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

choice!(Gauge {
    Bar = "bar" Both("Bar", "Barra"),
    BarAndNumber = "bar_and_number" Both("Bar and number", "Barra e número"),
    Number = "number" Both("Number", "Número"),
    NumberOnBlack = "white_on_black" Both("White on black", "Em preto"),
    ThreeBlocks = "three_blocks" Both("Three blocks", "Três blocos"),
    FiveBlocks = "five_blocks" Both("Five blocks", "Cinco blocos"),
    Hidden = "hidden" Both("Hidden", "Oculta"),
});

/// Where the device starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpensOn {
    Favorites,
    Dolphin,
}

choice!(OpensOn {
    Favorites = "favorites" Both("Favorites", "Favoritos"),
    Dolphin = "dolphin" Both("Dolphin", "Golfinho"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AngrierAfter {
    Minutes30,
    Hour,
    Hours2,
    Hours4,
    Hours6,
    Hours8,
    Hours12,
    Hours24,
    Hours48,
    Never,
}

impl AngrierAfter {
    pub const fn seconds(self) -> Option<u32> {
        Some(match self {
            Self::Minutes30 => 30 * 60,
            Self::Hour => 3600,
            Self::Hours2 => 2 * 3600,
            Self::Hours4 => 4 * 3600,
            Self::Hours6 => 6 * 3600,
            Self::Hours8 => 8 * 3600,
            Self::Hours12 => 12 * 3600,
            Self::Hours24 => 24 * 3600,
            Self::Hours48 => 48 * 3600,
            Self::Never => return None,
        })
    }
}

choice!(AngrierAfter {
    Minutes30 = "30min" same("30 min"),
    Hour = "1h" same("1 h"),
    Hours2 = "2h" same("2 h"),
    Hours4 = "4h" same("4 h"),
    Hours6 = "6h" same("6 h"),
    Hours8 = "8h" same("8 h"),
    Hours12 = "12h" same("12 h"),
    Hours24 = "24h" same("24 h"),
    Hours48 = "48h" same("48 h"),
    Never = "never" common::NEVER,
});

/// How often a mod or a script asks before it sends, after the person started it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModsSend {
    EachTime,
    /// The first yes is for all that it sends until it is over, the device locks or Back stops it.
    Once,
}

choice!(ModsSend {
    EachTime = "each_time" Both("Ask each time", "Pedir sempre"),
    Once = "once" Both("Ask once", "Pedir uma vez"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ByCable {
    /// Each time that the cable goes in.
    Ask,
    Allow,
}

choice!(ByCable {
    Ask = "ask" Both("Ask first", "Pedir antes"),
    Allow = "allow" Both("Allow", "Permitir"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    FoldersFirst,
    ByName,
}

choice!(Order {
    FoldersFirst = "folders_first" Both("Folders first", "Pastas antes"),
    ByName = "by_name" Both("By name", "Por nome"),
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathShown {
    None,
    Folder,
    /// "/e/n/cards".
    Short,
    Whole,
}

choice!(PathShown {
    None = "none" Both("None", "Nenhum"),
    Folder = "folder" Both("Folder", "Pasta"),
    Short = "short" Both("Short", "Curto"),
    Whole = "whole" Both("Whole", "Inteiro"),
});

pub(crate) const LOCK_AFTER: Both = Both("Lock after", "Bloquear em");

impl Choice for Language {
    const ALL: &'static [Self] = &Self::ALL;

    fn key(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Portuguese => "pt-BR",
        }
    }

    fn words(self) -> Both {
        same(self.name())
    }
}

impl Choice for Turn {
    const ALL: &'static [Self] = &Self::ALL;

    fn key(self) -> &'static str {
        match self {
            Self::Landscape => "sideways",
            Self::LeftHanded => "left_hand",
            Self::Portrait => "upright",
        }
    }

    fn words(self) -> Both {
        words::turn(self)
    }
}

/// The group of what every screen is shown with.
const DEVICE: &str = "device";
const LANGUAGE: &str = "language";
const GRIP: &str = "grip";
const HAND: &str = "left_handed";
const SOUND: &str = "sound";

impl Settings {
    fn each_of_device(&self, to: &mut dyn FnMut(&'static str, &Setting<'_>)) {
        fn say<V: Value>(
            (key, words, page): (&'static str, Both, &'static str),
            now: &V,
            first: &V,
            to: &mut dyn FnMut(&'static str, &Setting<'_>),
        ) {
            let (is_only_for_person, counts) = (false, Counts::AtOnce);
            let setting = Setting { key, words, kind: V::KIND, is_only_for_person, page, counts, now: "", first: "" };
            give(setting, now, first, &mut |setting| to(DEVICE, setting));
        }
        say((LANGUAGE, words::LANGUAGE, "settings.language"), &self.language, &Language::English, to);
        say((GRIP, words::GRIP, "settings.display"), &self.turn, &Turn::Landscape, to);
        say((HAND, words::turn(Turn::LeftHanded), "settings.display"), &self.is_left_handed, &false, to);
        self.sound.iter().for_each(|sound| say((SOUND, words::SOUND, "settings.sound"), sound, &true, to));
    }

    fn set_of_device(&mut self, key: &str, to: Option<&str>) -> Result<(), Unset> {
        match (key, &mut self.sound) {
            (LANGUAGE, _) => self.language = read(to, Language::English)?,
            (GRIP, _) => self.turn = read(to, Turn::Landscape)?,
            (HAND, _) => self.is_left_handed = read(to, false)?,
            (SOUND, Some(sound)) => *sound = read(to, true)?,
            _ => return Err(Unset::NotFound),
        }
        Ok(())
    }
}

/// Without the passcode.
impl Groups for Settings {
    fn each(&self, to: &mut dyn FnMut(&'static str, &Setting<'_>)) {
        self.each_of_device(to);
        self.display.each(&mut |setting| to("display", setting));
        self.speaker.each(&mut |setting| to("speaker", setting));
        self.lock.each(&mut |setting| to("lock", setting));
        self.lock_shows.each(&mut |setting| to("lock_shows", setting));
        self.line.each(&mut |setting| to("line", setting));
        self.home.each(&mut |setting| to("home", setting));
        self.dolphin.each(&mut |setting| to("dolphin", setting));
        self.mods.each(&mut |setting| to("mods", setting));
        self.connection.each(&mut |setting| to("connection", setting));
        self.files.each(&mut |setting| to("files", setting));
    }

    fn set(&mut self, name: &str, to: Option<&str>, by: By) -> Result<(), Unset> {
        match name.split_once('.') {
            Some((DEVICE, key)) => self.set_of_device(key, to),
            Some(("display", key)) => self.display.set(key, to, by),
            Some(("speaker", key)) => self.speaker.set(key, to, by),
            Some(("lock", key)) => self.lock.set(key, to, by),
            Some(("lock_shows", key)) => self.lock_shows.set(key, to, by),
            Some(("line", key)) => self.line.set(key, to, by),
            Some(("home", key)) => self.home.set(key, to, by),
            Some(("dolphin", key)) => self.dolphin.set(key, to, by),
            Some(("mods", key)) => self.mods.set(key, to, by),
            Some(("connection", key)) => self.connection.set(key, to, by),
            Some(("files", key)) => self.files.set(key, to, by),
            _ => Err(Unset::NotFound),
        }
    }
}
