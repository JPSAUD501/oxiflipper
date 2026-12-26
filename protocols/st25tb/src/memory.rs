// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use oxiflipper_nfc::Seen;

use crate::Identity;

/// Which chip it is. The older names are of the same chips.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Model {
    /// ST25TB512-AT, or SRI512.
    St25tb512At,
    /// ST25TB512-AC, or SRT512.
    St25tb512Ac,
    Srix512,
    /// ST25TB02K, or SRI2K.
    St25tb02k,
    /// ST25TB04K, or SRI4K.
    St25tb04k,
    Srix4k,
}

impl Model {
    pub const ALL: [Self; 6] =
        [Self::St25tb512At, Self::St25tb512Ac, Self::Srix512, Self::St25tb02k, Self::St25tb04k, Self::Srix4k];

    /// Its name in a file.
    pub const fn name(self) -> &'static str {
        match self {
            Self::St25tb512At => "512AT",
            Self::St25tb512Ac => "512AC",
            Self::Srix512 => "X512",
            Self::St25tb02k => "2K",
            Self::St25tb04k => "4K",
            Self::Srix4k => "X4K",
        }
    }

    /// What is printed on the chip, or on the older one that it follows.
    pub const fn chip(self) -> &'static str {
        match self {
            Self::St25tb512At => "ST25TB512-AT",
            Self::St25tb512Ac => "ST25TB512-AC",
            Self::Srix512 => "SRIX512",
            Self::St25tb02k => "ST25TB02K",
            Self::St25tb04k => "ST25TB04K",
            Self::Srix4k => "SRIX4K",
        }
    }

    /// What the same chip was called before.
    pub const fn older(self) -> Option<&'static str> {
        match self {
            Self::St25tb512At => Some("SRI512"),
            Self::St25tb512Ac => Some("SRT512"),
            Self::St25tb02k => Some("SRI2K"),
            Self::St25tb04k => Some("SRI4K"),
            Self::Srix512 | Self::Srix4k => None,
        }
    }

    /// How many blocks it has, the system block not counted.
    pub const fn blocks(self) -> u8 {
        match self {
            Self::St25tb512At | Self::St25tb512Ac | Self::Srix512 => 16,
            Self::St25tb02k => 64,
            Self::St25tb04k | Self::Srix4k => 128,
        }
    }

    /// What a block is for.
    pub const fn use_of(self, block: u8) -> Use {
        match block {
            0..=4 if !matches!(self, Self::St25tb512At) => Use::OneTime,
            5 | 6 => Use::Counter,
            _ => Use::Free,
        }
    }

    /// All of its blocks, the system block last.
    pub fn places(self) -> impl Iterator<Item = Place> {
        (0..self.blocks()).map(Place::Block).chain([Place::System])
    }

    pub const fn has(self, place: Place) -> bool {
        match place {
            Place::Block(block) => block < self.blocks(),
            Place::System => true,
        }
    }

    /// Whether the system block says that a block cannot be written any more.
    pub fn is_locked(self, system: [u8; 4], block: u8) -> bool {
        let bit = match (self, block) {
            (Self::St25tb512At | Self::St25tb512Ac | Self::Srix512, 0..=15) => block,
            // The larger ones protect 7 and 8 together, and what is before them never.
            (Self::St25tb02k | Self::St25tb04k | Self::Srix4k, 7..=15) => block.max(8),
            _ => return false,
        };
        u16::from_le_bytes([system[2], system[3]]) >> bit & 1 == 0
    }
}

/// What can be done with a block. Reading one shows nothing of this.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// A bit that is 0 stays 0, until the higher bits of the counter in block 6 change.
    OneTime,
    /// A number that only goes down.
    Counter,
    Free,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Block(u8),
    /// What protects the blocks, and 8 bits that can be written once. Nothing brings back a bit that became 0 here.
    System,
}

impl Place {
    /// Where the card has it.
    pub(crate) const fn address(self) -> u8 {
        match self {
            Self::Block(block) => block,
            Self::System => crate::command::SYSTEM,
        }
    }
}

const SYSTEM: u8 = 128;
const ROOM: usize = SYSTEM as usize + 1;

/// Which places of a card something is true of.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Places(Seen<5>);

impl Places {
    pub const fn none() -> Self {
        Self(Seen::new(ROOM as u16))
    }

    /// None is when no chip has such a block.
    const fn index(place: Place) -> Option<u8> {
        match place {
            Place::Block(block) if block < SYSTEM => Some(block),
            Place::Block(_) => None,
            Place::System => Some(SYSTEM),
        }
    }

    pub fn add(&mut self, place: Place) {
        Self::index(place).into_iter().for_each(|index| self.0.mark(index.into()));
    }

    pub fn has(&self, place: Place) -> bool {
        Self::index(place).is_some_and(|index| self.0.has(index.into()))
    }
}

/// All that is on a card, and which parts of it are known.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Memory {
    pub identity: Identity,
    pub model: Model,
    blocks: [[u8; 4]; ROOM],
    known: Places,
}

impl Memory {
    /// Of a card of which nothing was read yet.
    pub const fn new(identity: Identity, model: Model) -> Self {
        Self { identity, model, blocks: [[0; 4]; ROOM], known: Places::none() }
    }

    /// The bytes in the order of the card, which has the lowest one first. None is what was not read, or is not there.
    pub fn get(&self, place: Place) -> Option<[u8; 4]> {
        let index = Places::index(place)?;
        (self.model.has(place) && self.known.has(place)).then(|| self.blocks[usize::from(index)])
    }

    /// Changes nothing when the card has no such place.
    pub fn set(&mut self, place: Place, bytes: [u8; 4]) {
        if let Some(index) = Places::index(place).filter(|_| self.model.has(place)) {
            self.blocks[usize::from(index)] = bytes;
            self.known.add(place);
        }
    }

    /// The two numbers that only go down.
    pub fn counters(&self) -> [Option<u32>; 2] {
        [5, 6].map(|block| self.get(Place::Block(block)).map(u32::from_le_bytes))
    }

    /// Whether a block cannot be written any more. None is when the system block was not read.
    pub fn is_locked(&self, block: u8) -> Option<bool> {
        self.get(Place::System).map(|system| self.model.is_locked(system, block))
    }

    /// What was not read, in order.
    pub fn missing(&self) -> impl Iterator<Item = Place> {
        self.model.places().filter(|place| !self.known.has(*place))
    }
}
