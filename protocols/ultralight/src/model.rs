// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_stays::Stays;

use Model::*;

/// Every tag of the family that Momentum tells apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Stays)]
pub enum Model {
    Ultralight,
    UltralightC,
    Ntag203,
    Ultralight11,
    Ultralight21,
    Ntag213,
    Ntag215,
    Ntag216,
    NtagI2c1k,
    NtagI2c2k,
    NtagI2cPlus1k,
    NtagI2cPlus2k,
}

/// Which counters a tag has a command for. Those of an Ultralight C and an NTAG203 are in a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Counters {
    None,
    /// Of its readings, which the tag counts by itself. It is number 2.
    Readings,
    /// Three that a reader can add to, each with a flag that says if that was cut short.
    Three,
}

/// Where a page is in the tag. Only an NTAG I2C has more than one sector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub sector: u8,
    pub page: u8,
}

/// Pages that are side by side in the tag and in the file.
#[derive(Clone, Copy, Debug)]
struct Run {
    first: u16,
    count: u16,
    sector: u8,
    page: u8,
}

const fn run(first: u16, count: u16, sector: u8, page: u8) -> Run {
    Run { first, count, sector, page }
}

const I2C_1K: &[Run] = &[run(0, 227, 0, 0), run(227, 2, 0, 0xE8), run(229, 2, 3, 0xF8)];
const I2C_2K: &[Run] = &[run(0, 256, 0, 0), run(256, 225, 1, 0), run(481, 2, 1, 0xE8), run(483, 2, 3, 0xF8)];
// The last one is the same registers once more, where readers of the older NTAG I2C look for them.
const PLUS_1K: &[Run] = &[run(0, 234, 0, 0), run(234, 2, 0, 0xEC), run(234, 2, 3, 0xF8)];
const PLUS_2K: &[Run] = &[run(0, 234, 0, 0), run(234, 2, 0, 0xEC), run(236, 256, 1, 0), run(234, 2, 3, 0xF8)];

impl Model {
    pub const ALL: [Self; 12] = [
        Ultralight,
        UltralightC,
        Ntag203,
        Ultralight11,
        Ultralight21,
        Ntag213,
        Ntag215,
        Ntag216,
        NtagI2c1k,
        NtagI2c2k,
        NtagI2cPlus1k,
        NtagI2cPlus2k,
    ];

    /// Its name in a file.
    pub const fn name(self) -> &'static str {
        match self {
            Ultralight => "Mifare Ultralight",
            UltralightC => "Mifare Ultralight C",
            Ntag203 => "NTAG203",
            Ultralight11 => "Mifare Ultralight 11",
            Ultralight21 => "Mifare Ultralight 21",
            Ntag213 => "NTAG213",
            Ntag215 => "NTAG215",
            Ntag216 => "NTAG216",
            NtagI2c1k => "NTAG I2C 1K",
            NtagI2c2k => "NTAG I2C 2K",
            NtagI2cPlus1k => "NTAG I2C Plus 1K",
            NtagI2cPlus2k => "NTAG I2C Plus 2K",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|model| model.name() == name)
    }

    /// From the answer to GET_VERSION. One that nobody knows is taken for the first Ultralight, as Momentum does: every tag
    /// of the family has its 16 pages.
    pub const fn from_version(version: &[u8; 8]) -> Self {
        let [_, _, _, subtype, major, minor, size, _] = *version;
        if subtype == 5 && major == 2 {
            match (minor, size) {
                (1, 0x13) => return NtagI2c1k,
                (1, 0x15) => return NtagI2c2k,
                (2, 0x13) => return NtagI2cPlus1k,
                (2, 0x15) => return NtagI2cPlus2k,
                _ => {}
            }
        }
        match size {
            0x00 | 0x0B => Ultralight11,
            0x0E => Ultralight21,
            0x0F => Ntag213,
            0x11 => Ntag215,
            0x13 => Ntag216,
            _ => Ultralight,
        }
    }

    pub const fn pages(self) -> u16 {
        match self {
            Ultralight => 16,
            Ultralight11 => 20,
            Ultralight21 => 41,
            Ntag203 => 42,
            Ntag213 => 45,
            UltralightC => 48,
            Ntag215 => 135,
            Ntag216 | NtagI2c1k => 231,
            NtagI2cPlus1k => 236,
            NtagI2c2k => 485,
            NtagI2cPlus2k => 492,
        }
    }

    /// The pages that are for whoever uses the tag. Those before and after them can change a tag for good.
    pub const fn user_pages(self) -> [Range<u16>; 2] {
        const NONE: Range<u16> = 0..0;
        match self {
            Ultralight | Ultralight11 => [4..16, NONE],
            Ultralight21 => [4..36, NONE],
            UltralightC | Ntag203 | Ntag213 => [4..40, NONE],
            Ntag215 => [4..130, NONE],
            Ntag216 | NtagI2c1k | NtagI2cPlus1k => [4..226, NONE],
            NtagI2c2k => [4..480, NONE],
            NtagI2cPlus2k => [4..226, 236..492],
        }
    }

    /// The first of the four pages with the settings, the password and its answer.
    pub const fn settings(self) -> Option<u16> {
        match self {
            Ultralight11 => Some(16),
            Ultralight21 => Some(37),
            Ntag213 => Some(41),
            Ntag215 => Some(131),
            Ntag216 | NtagI2cPlus1k | NtagI2cPlus2k => Some(227),
            Ultralight | UltralightC | Ntag203 | NtagI2c1k | NtagI2c2k => None,
        }
    }

    /// The page with the bits that lock those from 16 on.
    pub(crate) const fn late_locks(self) -> Option<u16> {
        match self {
            Ultralight | Ultralight11 => None,
            Ultralight21 => Some(36),
            UltralightC | Ntag203 | Ntag213 => Some(40),
            Ntag215 => Some(130),
            Ntag216 | NtagI2c1k | NtagI2cPlus1k | NtagI2cPlus2k => Some(226),
            NtagI2c2k => Some(480),
        }
    }

    /// The pages that a tag never shows: the password and its answer, or the key.
    pub fn hidden(self) -> Range<u16> {
        match (self, self.settings()) {
            (UltralightC, _) => 44..48,
            (_, Some(settings)) => settings + 2..settings + 4,
            (_, None) => 0..0,
        }
    }

    pub const fn counters(self) -> Counters {
        match self {
            Ultralight11 | Ultralight21 => Counters::Three,
            Ntag213 | Ntag215 | Ntag216 => Counters::Readings,
            _ => Counters::None,
        }
    }

    /// Whether it says who it is. These can give many pages at once too.
    pub const fn has_version(self) -> bool {
        !matches!(self, Ultralight | UltralightC | Ntag203)
    }

    pub const fn has_signature(self) -> bool {
        self.has_version() && !matches!(self, NtagI2c1k | NtagI2c2k)
    }

    pub const fn has_sectors(self) -> bool {
        matches!(self, NtagI2c1k | NtagI2c2k | NtagI2cPlus1k | NtagI2cPlus2k)
    }

    pub const fn is_plus(self) -> bool {
        matches!(self, NtagI2cPlus1k | NtagI2cPlus2k)
    }

    fn runs(self) -> &'static [Run] {
        const ONE: &[Run] = &[run(0, 231, 0, 0)];
        match self {
            NtagI2c1k => I2C_1K,
            NtagI2c2k => I2C_2K,
            NtagI2cPlus1k => PLUS_1K,
            NtagI2cPlus2k => PLUS_2K,
            _ => ONE,
        }
    }

    /// Where a page of the file is in the tag, and where the pages end that are side by side with it.
    pub fn place(self, page: u16) -> Option<(Place, u16)> {
        let run = self.runs().iter().find(|run| (run.first..run.first + run.count).contains(&page))?;
        let place = Place { sector: run.sector, page: run.page.wrapping_add((page - run.first) as u8) };
        (page < self.pages()).then_some((place, (run.first + run.count).min(self.pages())))
    }

    /// Which page of the file is at this place. The tag has holes.
    #[inline]
    pub fn page_at(self, place: Place) -> Option<u16> {
        let at = u16::from(place.page);
        if !self.has_sectors() {
            // A reader waits for this, four times or more in one answer.
            return (place.sector == 0 && at < self.pages()).then_some(at);
        }
        let is_there = |run: &&Run| {
            let start = u16::from(run.page);
            run.sector == place.sector && (start..start + run.count).contains(&at)
        };
        let run = self.runs().iter().find(is_there)?;
        Some(run.first + at - u16::from(run.page)).filter(|page| *page < self.pages())
    }
}
