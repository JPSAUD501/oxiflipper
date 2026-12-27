// SPDX-License-Identifier: GPL-3.0-only

//! Calypso, the cards for transport of Paris, Montréal, Israel and many more places, as Metroflip reads them. luu176
//! wrote it, and DocSystem worked out Navigo and Opus.
//!
//! A card has files with records of 29 bytes, and says them to anybody. [`Reading`] asks for all of those that somebody
//! knows, whatever the network, so a card of a network that nobody can explain so far is still saved whole. What the
//! records say is different for each network, and here for three: [`navigo`], [`opus`] and [`ravkav`]. Of the others only
//! the [`Network`] is known.
//!
//! None of it was tried on a card. Metroflip only asks cards of type B, and so should who uses this.

mod file;
pub mod navigo;
pub mod opus;
pub mod ravkav;
mod reading;
mod tree;

pub use file::{Key, Loading, lines, records};
pub use reading::Reading;

use oxiflipper_stays::Stays;

use crate::Date;
use crate::bits::{bits, u32_at};

pub const RECORD: usize = 29;

pub type Record = [u8; RECORD];

/// A file by what is in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum File {
    /// The chip and its number.
    Chip,
    /// The network, and whose card it is.
    Environment,
    Contracts,
    /// How much of the contracts is left.
    Counters,
    Events,
    SpecialEvents,
    /// The money on a Rav-Kav.
    Purse,
}

impl File {
    /// In the order in which they are read.
    pub const ALL: [Self; 7] = [
        Self::Chip,
        Self::Environment,
        Self::Contracts,
        Self::Counters,
        Self::Events,
        Self::SpecialEvents,
        Self::Purse,
    ];

    pub const fn id(self) -> u16 {
        match self {
            Self::Chip => 0x0002,
            Self::Environment => 0x2001,
            Self::Contracts => 0x2020,
            Self::Counters => 0x2069,
            Self::Events => 0x2010,
            Self::SpecialEvents => 0x2040,
            Self::Purse => 0x202A,
        }
    }

    /// How many records of it are read.
    pub const fn records(self) -> u8 {
        match self {
            Self::Contracts => 4,
            Self::Events | Self::SpecialEvents => 3,
            _ => 1,
        }
    }
}

/// A record by its file and its number, which starts at 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub file: File,
    pub record: u8,
}

const PLACES: usize = 14;

impl Place {
    pub fn all() -> impl Iterator<Item = Self> {
        File::ALL.into_iter().flat_map(|file| (1..=file.records()).map(move |record| Self { file, record }))
    }

    fn index(self) -> Option<usize> {
        Self::all().position(|place| place == self)
    }
}

/// The records of a card that were read.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Memory {
    records: [Option<Record>; PLACES],
}

impl Memory {
    pub fn get(&self, place: Place) -> Option<&Record> {
        self.records[place.index()?].as_ref()
    }

    /// A shorter record gets zeros at its end, and what is longer is cut. A place that is not read is left out.
    pub fn set(&mut self, place: Place, bytes: &[u8]) {
        let Some(at) = place.index() else { return };
        let mut record = [0; RECORD];
        for (to, from) in record.iter_mut().zip(bytes) {
            *to = *from;
        }
        self.records[at] = Some(record);
    }

    /// All that is known, in the order of the reading.
    pub fn records(&self) -> impl Iterator<Item = (Place, &Record)> {
        Place::all().zip(&self.records).filter_map(|(place, record)| Some((place, record.as_ref()?)))
    }

    /// The number of the chip.
    pub fn number(&self) -> Option<u32> {
        u32_at(self.first(File::Chip)?, 16)
    }

    pub fn network(&self) -> Option<Network> {
        self.first(File::Environment).map(Network::of)
    }

    fn first(&self, file: File) -> Option<&Record> {
        self.get(Place { file, record: 1 })
    }

    /// The records of a file in which something is written, with their numbers.
    fn written(&self, file: File) -> impl Iterator<Item = (u8, &Record)> {
        self.records()
            .filter(move |(place, record)| place.file == file && **record != [0; RECORD])
            .map(|(place, record)| (place.record, record))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Network {
    Mobib,
    Opus,
    Viva,
    PassPass,
    /// Of Montpellier.
    Tam,
    /// Of Lille.
    Transpole,
    Oura,
    Navigo,
    KorriGo,
    Tisseo,
    Envibus,
    Gironde,
    RavKav,
    /// By the number of the country in ISO 3166, and the number that the network has there.
    Other {
        country: u16,
        network: u16,
    },
}

impl Network {
    fn of(environment: &Record) -> Self {
        // Three decimal digits, but nobody forbids others.
        let digit = |at| bits(environment, at, 4) as u16;
        let number = |at| digit(at) * 100 + digit(at + 4) * 10 + digit(at + 8);
        let (country, network) = (number(13), number(25));
        match (country, network) {
            (56, 1) => Self::Mobib,
            (124, 1) => Self::Opus,
            (131, _) => Self::Viva,
            (250, 0) => Self::PassPass,
            (250, 64) => Self::Tam,
            (250, 149) => Self::Transpole,
            (250, 502) => Self::Oura,
            (250, 901) => Self::Navigo,
            (250, 908) => Self::KorriGo,
            (250, 916) => Self::Tisseo,
            (250, 920) => Self::Envibus,
            (250, 921) => Self::Gironde,
            // The card of Israel has its country somewhere else.
            _ if country == 376 || number(3) == 376 => Self::RavKav,
            _ => Self::Other { country, network },
        }
    }

    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Mobib => "Mobib",
            Self::Opus => "Opus",
            Self::Viva => "Viva",
            Self::PassPass => "Pass Pass",
            Self::Tam => "TaM",
            Self::Transpole => "Transpole",
            Self::Oura => "OùRA",
            Self::Navigo => "Navigo",
            Self::KorriGo => "KorriGo",
            Self::Tisseo => "Tisséo",
            Self::Envibus => "Envibus",
            Self::Gironde => "Gironde",
            Self::RavKav => "Rav-Kav",
            Self::Other { .. } => return None,
        })
    }
}

/// What a card says, for those networks that somebody can explain.
#[derive(Clone, Copy, Debug)]
pub enum Calypso<'a> {
    Navigo(navigo::Navigo<'a>),
    Opus(opus::Opus<'a>),
    RavKav(ravkav::RavKav<'a>),
    Other(Network),
}

impl<'a> Calypso<'a> {
    /// None is a card of which the environment was not read.
    pub fn new(memory: &'a Memory) -> Option<Self> {
        Some(match memory.network()? {
            Network::Navigo => Self::Navigo(navigo::Navigo { memory }),
            Network::Opus => Self::Opus(opus::Opus { memory }),
            Network::RavKav => Self::RavKav(ravkav::RavKav { memory }),
            other => Self::Other(other),
        })
    }
}

/// All dates count from the beginning of 1997.
fn day(number: u32) -> Date {
    Date::start_of(1997).plus(number as i32)
}

/// A birthday, with two digits in each byte.
fn birthday(number: u32) -> Option<Date> {
    let [century, year, month, day] = number.to_be_bytes().map(crate::bits::decimal);
    Date::new(u16::from(century?) * 100 + u16::from(year?), month?, day?)
}
