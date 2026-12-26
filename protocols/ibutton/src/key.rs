// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use crate::{Blank, Rom};

/// The sorts of keys, in the order in which upstream offers them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Protocol {
    Dallas(Model),
    Cyfral,
    Metakom,
}

/// What a key of Dallas is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Model {
    Ds1990,
    Ds1992,
    Ds1996,
    Ds1971,
    Ds1420,
    /// Any other family. It has a number, and what else it can do is not known here.
    Generic,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoryKind {
    Sram,
    Eeprom,
}

/// The largest memory of a key, that of a DS1996.
pub const LARGEST: usize = 8192;

/// Room for the memory of any key.
pub type Memory = [u8; LARGEST];

impl Protocol {
    pub const ALL: [Self; 8] = [
        Self::Dallas(Model::Ds1990),
        Self::Dallas(Model::Ds1992),
        Self::Dallas(Model::Ds1996),
        Self::Dallas(Model::Ds1971),
        Self::Dallas(Model::Ds1420),
        Self::Dallas(Model::Generic),
        Self::Cyfral,
        Self::Metakom,
    ];

    /// The name in files, which is also the one that upstream shows.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dallas(Model::Ds1990) => "DS1990",
            Self::Dallas(Model::Ds1992) => "DS1992",
            Self::Dallas(Model::Ds1996) => "DS1996",
            Self::Dallas(Model::Ds1971) => "DS1971",
            Self::Dallas(Model::Ds1420) => "DS1420",
            Self::Dallas(Model::Generic) => "(non-specific)",
            Self::Cyfral => "Cyfral",
            Self::Metakom => "Metakom",
        }
    }

    pub const fn manufacturer(self) -> &'static str {
        match self {
            Self::Dallas(_) => "Dallas",
            Self::Cyfral => "Cyfral",
            Self::Metakom => "Metakom",
        }
    }

    /// How many bytes its number has.
    pub const fn size(self) -> usize {
        match self {
            Self::Dallas(_) => 8,
            Self::Cyfral => 2,
            Self::Metakom => 4,
        }
    }

    pub const fn memory(self) -> Option<(MemoryKind, usize)> {
        match self {
            Self::Dallas(model) => model.memory(),
            Self::Cyfral | Self::Metakom => None,
        }
    }
}

impl Model {
    pub const fn of_family(family: u8) -> Self {
        match family {
            0x01 => Self::Ds1990,
            0x08 => Self::Ds1992,
            0x0C => Self::Ds1996,
            0x14 => Self::Ds1971,
            0x81 => Self::Ds1420,
            _ => Self::Generic,
        }
    }

    /// The first byte of its number. None when any is possible.
    pub const fn family(self) -> Option<u8> {
        match self {
            Self::Ds1990 => Some(0x01),
            Self::Ds1992 => Some(0x08),
            Self::Ds1996 => Some(0x0C),
            Self::Ds1971 => Some(0x14),
            Self::Ds1420 => Some(0x81),
            Self::Generic => None,
        }
    }

    pub const fn memory(self) -> Option<(MemoryKind, usize)> {
        match self {
            Self::Ds1992 => Some((MemoryKind::Sram, 128)),
            Self::Ds1996 => Some((MemoryKind::Sram, LARGEST)),
            Self::Ds1971 => Some((MemoryKind::Eeprom, 32)),
            Self::Ds1990 | Self::Ds1420 | Self::Generic => None,
        }
    }

    /// The blanks that can take the number of such a key, in the order in which they are tried.
    pub const fn blanks(self) -> &'static [Blank] {
        match self {
            // Upstream does not try a TM01x for a DS1420, although only the number is another one.
            Self::Ds1990 | Self::Ds1420 => &[Blank::Rw1990_1, Blank::Rw1990_2, Blank::Tm2004, Blank::Tm01x],
            Self::Ds1992 | Self::Ds1996 | Self::Ds1971 | Self::Generic => &[Blank::Tm2004],
        }
    }

    pub(crate) const fn has_overdrive(self) -> bool {
        matches!(self, Self::Ds1996)
    }

    /// An address in its memory, as it goes over the wire.
    pub(crate) const fn address(self, place: usize) -> ([u8; 2], usize) {
        ((place as u16).to_le_bytes(), if matches!(self, Self::Ds1971) { 1 } else { 2 })
    }
}

/// A key of Dallas. The model says what it can do, and in a file it may be another one than that of its family.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Dallas {
    pub model: Model,
    pub rom: Rom,
}

impl Dallas {
    pub const fn of(rom: Rom) -> Self {
        Self { model: Model::of_family(rom.family()), rom }
    }

    /// A key that a person made up. The family is that of the model and the check is worked out, except for a generic
    /// one: that takes any eight bytes, which is also how a key with a wrong check is made.
    pub fn by_hand(model: Model, bytes: [u8; 8]) -> Self {
        let mut rom = Rom(bytes);
        if let Some(family) = model.family() {
            rom.0[0] = family;
            rom = rom.corrected();
        }
        Self { model, rom }
    }
}

/// A key of Cyfral. Any two bytes are one, because each of its halves says two bits, and all four of those have a way
/// to be said.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Cyfral(pub [u8; 2]);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Metakom(pub [u8; 4]);

impl Metakom {
    /// Whether each byte has an even number of ones. No reader takes it otherwise.
    pub const fn is_right(self) -> bool {
        let [a, b, c, d] = self.0;
        is_even(a) && is_even(b) && is_even(c) && is_even(d)
    }
}

pub(crate) const fn is_even(byte: u8) -> bool {
    byte.count_ones().is_multiple_of(2)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Key {
    Dallas(Dallas),
    Cyfral(Cyfral),
    Metakom(Metakom),
}

impl Key {
    /// A key that a person made up, out of as many bytes as its number has.
    pub fn by_hand(protocol: Protocol, bytes: &[u8]) -> Option<Self> {
        Some(match protocol {
            Protocol::Dallas(model) => Self::Dallas(Dallas::by_hand(model, bytes.try_into().ok()?)),
            Protocol::Cyfral => Self::Cyfral(Cyfral(bytes.try_into().ok()?)),
            Protocol::Metakom => Self::Metakom(Metakom(bytes.try_into().ok()?)),
        })
    }

    pub const fn protocol(&self) -> Protocol {
        match self {
            Self::Dallas(key) => Protocol::Dallas(key.model),
            Self::Cyfral(_) => Protocol::Cyfral,
            Self::Metakom(_) => Protocol::Metakom,
        }
    }

    /// The bytes of its number, in the order in which they are shown and kept.
    pub const fn bytes(&self) -> &[u8] {
        match self {
            Self::Dallas(key) => &key.rom.0,
            Self::Cyfral(key) => &key.0,
            Self::Metakom(key) => &key.0,
        }
    }

    /// Whether a real key could have this number.
    pub fn is_right(&self) -> bool {
        match self {
            Self::Dallas(key) => key.rom.is_right(),
            Self::Cyfral(_) => true,
            Self::Metakom(key) => key.is_right(),
        }
    }
}

/// A key with what is in its memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Image<'a> {
    pub(crate) key: Key,
    memory: &'a [u8],
}

impl<'a> Image<'a> {
    /// Takes as much of the memory as the key has. None when it has more than that.
    pub fn new(key: Key, memory: &'a [u8]) -> Option<Self> {
        let size = key.protocol().memory().map_or(0, |(_, size)| size);
        Some(Self { key, memory: memory.get(..size)? })
    }

    pub const fn key(&self) -> Key {
        self.key
    }

    pub const fn memory(&self) -> &'a [u8] {
        self.memory
    }
}
