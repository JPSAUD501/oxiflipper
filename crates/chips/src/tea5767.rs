// SPDX-License-Identifier: GPL-3.0-only

//! The TEA5767, a radio for FM.
//!
//! Its five bytes, which are other ones when it is read, are from the datasheet of NXP (revision 5). The list of
//! stations is that of the FM Radio of Momentum, by Coolshrimp.

use core::ops::RangeInclusive;

use crate::bus::whole;
use crate::{Chip, Failed, Step};

const ADDRESS: u8 = 0x60;

const REST: u32 = 200_000;
const REST_IN_SEARCH: u32 = 20_000;

/// Where the person is, which says where the stations are and how the high tones were raised.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    /// And most of the world.
    Europe,
    Americas,
    Japan,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Up,
    Down,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Poor,
    Fair,
    Good,
    Excellent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status {
    pub khz: u32,
    pub is_stereo: bool,
    /// How strong the station is, up to 15.
    pub level: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fact {
    Playing(Status),
    /// A search got to the end of the band. The radio went back to where it was.
    NothingFound,
    Missing,
}

pub struct Radio {
    region: Region,
    khz: u32,
    is_muted: bool,
    search: Option<Direction>,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    Send,
    Rest,
    Read,
    Again,
}

impl Region {
    pub const ALL: [Self; 3] = [Self::Europe, Self::Americas, Self::Japan];

    /// The band that the chip can search, in kHz.
    pub const fn band(self) -> RangeInclusive<u32> {
        match self {
            Self::Europe | Self::Americas => 87_500..=108_000,
            Self::Japan => 76_000..=91_000,
        }
    }
}

impl Quality {
    const fn of(level: u8) -> Self {
        match level {
            0..=3 => Self::Poor,
            4..=7 => Self::Fair,
            8..=11 => Self::Good,
            _ => Self::Excellent,
        }
    }
}

impl Status {
    pub const fn quality(&self) -> Quality {
        Quality::of(self.level)
    }
}

/// The radio mixes with a wave this much above the station, in kHz.
const ABOVE: u32 = 225;
/// What that wave is compared with, in Hz: the crystal of the modules. The chip divides the wave by four first.
const CRYSTAL: u32 = 32_768;

/// How many times the crystal goes into the wave, to the nearest one.
const fn divider(khz: u32) -> u16 {
    ((4000 * (khz + ABOVE) + CRYSTAL / 2) / CRYSTAL) as u16
}

/// Stations are 50 kHz apart at the least, and a step of the divider is 8 kHz.
const fn khz(divider: u16) -> u32 {
    let khz = (divider as u32 * CRYSTAL / 4000).saturating_sub(ABOVE);
    (khz + 25) / 50 * 50
}

impl Radio {
    pub const fn new(region: Region, khz: u32) -> Self {
        Self { region, khz: Self::within(region, khz), is_muted: false, search: None, at: At::Send }
    }

    const fn within(region: Region, khz: u32) -> u32 {
        let band = region.band();
        if khz < *band.start() {
            *band.start()
        } else if khz > *band.end() {
            *band.end()
        } else {
            khz
        }
    }

    pub const fn khz(&self) -> u32 {
        self.khz
    }

    pub const fn is_muted(&self) -> bool {
        self.is_muted
    }

    pub const fn is_searching(&self) -> bool {
        self.search.is_some()
    }

    /// Goes to the end of the band when it is past it. A search stops.
    pub const fn tune(&mut self, khz: u32) {
        self.khz = Self::within(self.region, khz);
        self.search = None;
        self.at = At::Send;
    }

    /// Looks for the next strong station.
    pub const fn search(&mut self, direction: Direction) {
        self.search = Some(direction);
        self.at = At::Send;
    }

    pub const fn mute(&mut self, is_muted: bool) {
        self.is_muted = is_muted;
        self.at = At::Send;
    }

    /// The five bytes that say everything. After it gets power the chip has any of them, so all of them always go.
    fn bytes(&self, is_asleep: bool) -> [u8; 5] {
        let (search, from) = match self.search {
            None => (0, self.khz),
            Some(Direction::Up) => (0x40, self.khz + 100),
            Some(Direction::Down) => (0x40, self.khz - 100),
        };
        let [high, low] = divider(from).to_be_bytes();
        let mute = if self.is_muted || is_asleep { 0x80 } else { 0 };
        let up = if self.search == Some(Direction::Down) { 0 } else { 0x80 };
        // Stops only at a strong station, and mixes with a wave above it.
        let third = up | 0x60 | 0x10;
        // The crystal, and a soft mute of what is between stations. The datasheet does not allow the bit of the other
        // clock, 0x80 in the last byte, together with the one of the crystal.
        let sleep = if is_asleep { 0x40 } else { 0 };
        let band = if self.region == Region::Japan { 0x20 } else { 0 };
        let emphasis = if self.region == Region::Americas { 0x40 } else { 0 };
        [mute | search | high & 0x3F, low, third, sleep | band | 0x10 | 0x08, emphasis]
    }
}

/// What the five bytes that are read say.
struct Answer {
    is_ready: bool,
    is_at_the_end: bool,
    divider: u16,
    is_stereo: bool,
    level: u8,
}

impl Answer {
    const fn new([first, second, third, fourth, _]: [u8; 5]) -> Self {
        Self {
            is_ready: first & 0x80 != 0,
            is_at_the_end: first & 0x40 != 0,
            divider: u16::from_be_bytes([first & 0x3F, second]),
            is_stereo: third & 0x80 != 0,
            level: fourth >> 4,
        }
    }
}

impl Chip for Radio {
    type Fact = Fact;

    fn address(&self) -> Option<u8> {
        Some(ADDRESS)
    }

    fn step(&self) -> Step {
        match self.at {
            At::Send => Step::write(self.bytes(false)),
            At::Rest if self.search.is_some() => Step::Wait(REST_IN_SEARCH),
            At::Rest | At::Again => Step::Wait(REST),
            At::Read => Step::Read(5),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Fact> {
        let asked = core::mem::replace(&mut self.at, At::Rest);
        if answer.is_err() {
            self.search = None;
            self.at = At::Again;
            return Some(Fact::Missing);
        }
        match asked {
            At::Send => return None,
            At::Again => {
                self.at = At::Send;
                return None;
            }
            At::Rest => {
                self.at = At::Read;
                return None;
            }
            At::Read => {}
        }
        let Some(answer) = whole(answer).map(Answer::new) else { return Some(Fact::Missing) };
        if !answer.is_ready {
            return None;
        }
        if self.search.take().is_some() {
            // Tuned again without the search, to what was found or to where it was.
            self.at = At::Send;
            if answer.is_at_the_end {
                return Some(Fact::NothingFound);
            }
            self.khz = Self::within(self.region, khz(answer.divider));
        } else if answer.divider.abs_diff(divider(self.khz)) > 1 {
            // It lost its power and came back.
            self.at = At::Send;
            return None;
        }
        Some(Fact::Playing(Status { khz: self.khz, is_stereo: answer.is_stereo, level: answer.level }))
    }

    fn off(&self) -> Option<Step> {
        Some(Step::write(self.bytes(true)))
    }
}

/// A station of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Station {
    pub khz: u32,
    pub name: &'static str,
}

/// The station of the list that is at most 50 kHz away.
pub fn station(khz: u32) -> Option<&'static Station> {
    STATIONS.iter().find(|station| station.khz.abs_diff(khz) <= 50)
}

/// The stations of Toronto and of Miami, in the order of the band.
pub const STATIONS: [Station; 40] = [
    Station { khz: 88_100, name: "CIND Indie 88" },
    Station { khz: 88_900, name: "CIRV Portuguese" },
    Station { khz: 89_500, name: "CIUT FM" },
    Station { khz: 89_700, name: "89.7 K-Love" },
    Station { khz: 90_300, name: "Ici Musique" },
    Station { khz: 91_100, name: "JAZZ.FM91" },
    Station { khz: 92_300, name: "Zeta 92" },
    Station { khz: 92_500, name: "KiSS Radio" },
    Station { khz: 93_100, name: "Easy 93.1" },
    Station { khz: 93_500, name: "93.5 Today" },
    Station { khz: 93_900, name: "Urbana FM" },
    Station { khz: 94_100, name: "CBC Music" },
    Station { khz: 94_500, name: "Star 94.5" },
    Station { khz: 95_700, name: "Ritmo 95.7" },
    Station { khz: 95_900, name: "KX96" },
    Station { khz: 96_300, name: "Classical 96.3" },
    Station { khz: 96_500, name: "Power 96" },
    Station { khz: 97_300, name: "Hits 97.3" },
    Station { khz: 98_100, name: "CHFI" },
    Station { khz: 98_300, name: "Mix 98.3" },
    Station { khz: 98_700, name: "Flow 98.7" },
    Station { khz: 99_100, name: "99 Jamz" },
    Station { khz: 99_500, name: "Viva FM" },
    Station { khz: 99_900, name: "99.9 Kiss Country" },
    Station { khz: 100_300, name: "Rumba FM" },
    Station { khz: 100_700, name: "Y100.7" },
    Station { khz: 101_100, name: "The Rock Station" },
    Station { khz: 101_300, name: "CMR Diversity" },
    Station { khz: 101_500, name: "101.5 Lite FM" },
    Station { khz: 102_100, name: "102.1 Edge" },
    Station { khz: 102_700, name: "102.7 The Beach" },
    Station { khz: 103_500, name: "The Beat 103.5" },
    Station { khz: 103_900, name: "Proud FM" },
    Station { khz: 104_500, name: "CHUM" },
    Station { khz: 105_100, name: "HOT 105" },
    Station { khz: 105_500, name: "VIBE1055 FM" },
    Station { khz: 106_500, name: "106.5 Elmnt" },
    Station { khz: 106_700, name: "106.7 El Zol" },
    Station { khz: 107_100, name: "Q107" },
    Station { khz: 107_500, name: "Amor 107.5" },
];
