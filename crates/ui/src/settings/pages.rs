// SPDX-License-Identifier: GPL-3.0-only

//! What the pages of Settings change. Whoever does something by one of these, such as the light or the battery, looks it
//! up here, and knows no page.

use oxiflipper_design::{Gauge, Text};
use oxiflipper_stays::Stays;

use super::same;
use crate::{
    choice, options,
    options::{Kind, Number, Plain, Value},
    words::{Both, common},
};

options! {
    /// What moves, and when.
    pub struct Vibration on "settings.sound" {
        /// With what is said by a signal.
        pub on: bool = true => Both("Vibration", "Vibração"),
        /// How long a key does, from 1 to 9. See [`KEYS_VIBRATE`].
        pub keys: Number<0, 9> = Number::near(0) => Both("Keys vibrate", "Teclas vibram"),
        pub when: KeysWhen = KeysWhen::Both => Both("When", "Quando"),
        /// A very short one at the end of a list, and when a held key took.
        pub ticks: bool = true => Both("Ticks", "Toques"),
    }
}

/// How long a key vibrates, in milliseconds, from 1 to 9. As in Momentum.
pub const KEYS_VIBRATE: [u8; 9] = [13, 16, 19, 21, 24, 27, 30, 33, 36];

options! {
    /// How the time is written, on every screen.
    pub struct Clock on "settings.clock" {
        pub hours: Hours = Hours::H24 => Both("Shown as", "Formato"),
        /// With 12 hours.
        pub midnight: Midnight = Midnight::Zero => Both("Midnight", "Meia-noite"),
        pub date: DateOrder = DateOrder::DayFirst => Both("Date order", "Ordem"),
    }
}

options! {
    pub struct Power on "settings.battery" {
        /// Without a key and with nothing going on, no cable and no alarm.
        pub off_after: OffAfter = OffAfter::Never => Both("Turns itself off", "Desligar sozinho"),
        /// In percent.
        pub charge_up_to: Number<5, 100, 5> = Number::near(100) => Both("Charge up to", "Carregar até"),
    }
}

options! {
    /// What a new file is called when nobody types a name.
    pub struct Names on "settings.card" {
        pub by: NamesBy = NamesBy::Date => Both("New names", "Nomes novos"),
        /// What it is, such as "Gate", comes before that.
        pub word_first: bool = true => Both("Name first", "Nome antes"),
    }
}

options! {
    /// What it says that it is, to a phone and to a computer.
    pub struct Identity on "settings.name" {
        /// Empty for the one it was made with.
        pub name: OwnName = OwnName::EMPTY => @next_connection Both("Name", "Nome"),
        /// The Bluetooth address, the name on USB and the serial number change with it.
        pub address: bool = false => @next_connection Both("Address", "Endereço"),
    }
}

options! {
    pub struct Advanced on "settings.advanced" {
        pub units: Units = Units::Metric => Both("Units", "Unidades"),
        pub long_names: LongNames = LongNames::LineByLine => Both("Long names", "Nomes longos"),
        /// What a phone and a computer draw.
        pub case_color: CaseColor = CaseColor::Real => @next_connection Both("Case color", "Cor da caixa"),
    }
}

options! {
    /// What the lock has on it.
    pub struct LockShows on "settings.lock.shows" {
        pub time: bool = true => Both("Time", "Hora"),
        /// While the time is there.
        pub seconds: bool = false => Both("Seconds", "Segundos"),
        pub date: bool = true => Both("Date", "Data"),
        pub line: bool = true => Both("Top bar", "Barra do topo"),
        /// The words. The keys are the same without them.
        pub hint: bool = true => Both("How to open it", "Como abrir"),
        /// It goes on behind the time.
        pub dolphin: bool = false => Both("Dolphin behind", "Golfinho atrás"),
        /// The dolphin behind does, for as long as somebody can see it. Without this it stands still.
        pub motion: bool = true => Both("Dolphin moves", "Golfinho se move"),
        /// It comes down as the device locks, and goes up as it opens. Without this it is simply there.
        pub slides: bool = true => Both("Cover slides", "Capa desliza"),
    }
}

options! {
    /// The bar over a screen, which says how the device is.
    pub struct StatusLine on "settings.line" {
        pub battery: Gauge = Gauge::Bar => Both("Battery", "Bateria"),
        pub clock: bool = true => Both("Clock", "Relógio"),
        /// That something waits is always there.
        pub marks: bool = true => Both("Marks", "Marcas"),
        pub frame: bool = false => Both("Frame", "Moldura"),
        pub dark_band: bool = false => Both("Dark band", "Faixa escura"),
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
    pub struct Home on "settings.home" {
        /// Where the device starts, and where Back ends.
        pub opens_on: OpensOn = OpensOn::Favorites => Both("Opens on", "Abre em"),
        /// How far the first start came. At its end it never comes back by itself.
        pub start: Number<0, 6> = Number::near(0) => Both("First start", "Primeiro início"),
        /// The person was told what the arrows do on the screen of the dolphin.
        pub knows_arrows: bool = false => Both("Arrows explained", "Setas explicadas"),
        /// The dolphin was glad about the first one already.
        pub had_card: bool = false => Both("First card", "Primeiro cartão"),
        pub had_remote: bool = false => Both("First remote", "Primeiro controle"),
        pub had_gate: bool = false => Both("First gate", "Primeiro portão"),
        /// The day of the first start, in days since 1970. 0 until the clock is set.
        pub born: Number<0, 100_000> = Number::near(0) => Both("Birthday", "Aniversário"),
        /// How many birthdays it had with the person.
        pub birthdays: Number<0, 100> = Number::near(0) => Both("Birthdays", "Aniversários"),
    }
}

options! {
    /// Where the person was at home, for after a restart: the selected row of each tab, and the place in the menu for who
    /// has that in place of the tabs.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct HomeRows on "settings.home" {
        read: Number<0, 999> = Number::near(0) => Both("Row in Read", "Linha em Ler"),
        favorites: Number<0, 999> = Number::near(0) => Both("Row in Favorites", "Linha em Favoritos"),
        remotes: Number<0, 999> = Number::near(0) => Both("Row in Remotes", "Linha em Controles"),
        cards: Number<0, 999> = Number::near(0) => Both("Row in Cards", "Linha em Cartões"),
        more: Number<0, 999> = Number::near(0) => Both("Row in More", "Linha em Mais"),
        menu: Number<0, 999> = Number::near(0) => Both("Place in the menu", "Lugar no menu"),
    }
}

impl HomeRows {
    /// In the order of the tabs, and then the menu.
    pub fn new(rows: [usize; 6]) -> Self {
        let [read, favorites, remotes, cards, more, menu] =
            rows.map(|row| Number::near(i32::try_from(row).unwrap_or(i32::MAX)));
        Self { read, favorites, remotes, cards, more, menu }
    }

    pub fn get(self) -> [usize; 6] {
        [self.read, self.favorites, self.remotes, self.cards, self.more, self.menu]
            .map(|row| usize::try_from(row.get()).unwrap_or(0))
    }
}

/// The name that the person gave the device: at most 8 letters and digits, because phones and USB take nothing else.
#[derive(Clone, PartialEq, Eq, Default, Stays)]
pub struct OwnName(Text<8>);

impl OwnName {
    const EMPTY: Self = Self(Text::EMPTY);

    pub fn new(name: &str) -> Option<Self> {
        name.bytes().all(|letter| letter.is_ascii_alphanumeric()).then_some(Self(Text::whole(name)?))
    }

    /// Nothing for the one it was made with.
    pub fn get(&self) -> Option<&str> {
        Some(self.0.as_str()).filter(|name| !name.is_empty())
    }
}

impl Value for OwnName {
    const KIND: Kind = Kind::Text { least: 0, most: 8 };

    fn plain(&self) -> Plain<'_> {
        Plain::Text(self.0.as_str())
    }

    fn from_plain(value: Plain<'_>) -> Option<Self> {
        let Plain::Text(text) = value else { return None };
        Self::new(text)
    }
}

choices! {
    /// How long the display stays lit without a key.
    StaysLit {
        Second = "1s" same("1 s"),
        Seconds5 = "5s" same("5 s"),
        Seconds10 = "10s" same("10 s"),
        Seconds15 = "15s" same("15 s"),
        Seconds30 = "30s" same("30 s"),
        Minute = "1min" same("1 min"),
        Seconds90 = "90s" same("90 s"),
        Minutes2 = "2min" same("2 min"),
        Minutes5 = "5min" same("5 min"),
        Minutes10 = "10min" same("10 min"),
        Minutes30 = "30min" same("30 min"),
        Always = "always" Both("Always", "Sempre"),
    }

    /// At which end of a press the keys vibrate.
    KeysWhen {
        Press = "press" Both("On press", "Ao apertar"),
        Release = "release" Both("On release", "Ao soltar"),
        Both = "both" Both("Both", "Nos dois"),
    }

    Hours {
        H24 = "24h" same("24 h"),
        H12 = "12h" same("12 h"),
    }

    /// What it is in the clock of 12 hours.
    Midnight {
        Twelve = "12" same("12:00"),
        Zero = "00" same("00:00"),
    }

    /// The page shows the day of today like this.
    DateOrder {
        DayFirst = "day_first" same("25/12/2026"),
        MonthFirst = "month_first" same("12/25/2026"),
        YearFirst = "year_first" same("2026/12/25"),
    }

    OffAfter {
        Never = "never" common::NEVER,
        Minutes5 = "5min" Both("In 5 min", "Em 5 min"),
        Minutes10 = "10min" Both("In 10 min", "Em 10 min"),
        Minutes15 = "15min" Both("In 15 min", "Em 15 min"),
        Minutes30 = "30min" Both("In 30 min", "Em 30 min"),
        Minutes45 = "45min" Both("In 45 min", "Em 45 min"),
        Hour = "1h" Both("In 1 h", "Em 1 h"),
        Minutes90 = "90min" Both("In 90 min", "Em 90 min"),
        Hours2 = "2h" Both("In 2 h", "Em 2 h"),
        Hours6 = "6h" Both("In 6 h", "Em 6 h"),
        Hours12 = "12h" Both("In 12 h", "Em 12 h"),
        Hours24 = "24h" Both("In 24 h", "Em 24 h"),
        Hours48 = "48h" Both("In 48 h", "Em 48 h"),
    }

    NamesBy {
        Date = "date" Both("Date", "Data"),
        Words = "words" Both("Words", "Palavras"),
    }

    Units {
        Metric = "metric" Both("Metric", "Métricas"),
        Imperial = "imperial" Both("Imperial", "Imperiais"),
    }

    /// How a name moves that does not fit in the lines there are.
    LongNames {
        /// Once, and then it stays.
        LineByLine = "line_by_line" Both("Line by line", "Por linha"),
        GoAround = "go_around" Both("Go around", "Dão a volta"),
        ToAndFro = "to_and_fro" Both("To and fro", "Vão e voltam"),
    }

    CaseColor {
        /// What the one-time memory says.
        Real = "real" Both("Real", "Real"),
        Black = "black" Both("Black", "Preta"),
        White = "white" Both("White", "Branca"),
        Clear = "clear" Both("Clear", "Incolor"),
    }

    AngrierAfter {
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
    }

    OpensOn {
        Favorites = "favorites" Both("Favorites", "Favoritos"),
        Dolphin = "dolphin" Both("Dolphin", "Golfinho"),
    }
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

choice!(Gauge {
    Bar = "bar" Both("Bar", "Barra"),
    BarAndNumber = "bar_and_number" Both("Bar and number", "Barra e número"),
    Number = "number" Both("Number", "Número"),
    NumberOnBlack = "number_on_black" Both("White on black", "Em preto"),
    ThreeBlocks = "three_blocks" Both("Three blocks", "Três blocos"),
    FiveBlocks = "five_blocks" Both("Five blocks", "Cinco blocos"),
    Hidden = "hidden" Both("Hidden", "Oculta"),
});
