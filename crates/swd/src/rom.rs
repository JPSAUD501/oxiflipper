// SPDX-License-Identifier: GPL-3.0-only

//! What is inside a chip. Behind an access port there is a list, the ROM table, and each of its entries is a part or
//! another list (ARM IHI 0029). Every one of them takes 4 KB of addresses or more, and says in the last words of these
//! who made it and what it is.
//!
//! [`Look`] reads that at one address. When it finds a list, [`entry_address`] and [`Entry::new`] go through it.

use crate::memory::Want;
use crate::parts::{Part, part};
use crate::registers::Designer;

/// So many entries fit before the words that say what the list is.
pub const MOST_ENTRIES: u16 = 960;

/// Where a word of a part is, from its beginning: four that say who made it, three that say which one, the four
/// that every part has, and what it can do.
const WORDS: [u16; 10] = [0xFE0, 0xFE4, 0xFE8, 0xFEC, 0xFD0, 0xFF0, 0xFF4, 0xFF8, 0xFFC, 0xFBC];
/// Only parts of the class 9 have the last one.
const EVERY_PART: usize = WORDS.len() - 1;

/// What is at an address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Component {
    pub designer: Designer,
    pub number: u16,
    pub revision: u8,
    /// Changes that whoever built the chip made, and corrections of a finished one.
    pub modified: u8,
    pub corrected: u8,
    /// How many times 4 KB it takes, as the exponent of a 2.
    pub size: u8,
    pub class: Class,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// A list, as the first ones are.
    RomTable,
    /// Something to debug with, and what it does, when it says so.
    CoreSight(Option<Architecture>),
    Verification,
    PeripheralTest,
    Dess,
    Generic,
    /// Something that the chip works with.
    System,
    Other(u8),
}

/// What a part of the class 9 does, whoever made it. The names and the numbers are those of ARM IHI 0029E, table B2-10.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Architecture {
    Ras,
    InstrumentationTrace,
    Watchpoints,
    FlashPatch,
    DebugV8M,
    DebugV8R,
    Sampling,
    EmbeddedTrace,
    CrossTrigger,
    DebugV8A,
    DebugV81A,
    DebugV82A,
    Performance,
    MemoryPort,
    JtagPort,
    TraceRouter,
    PowerRequests,
    UnknownPort,
    SerialTrace,
    SystemTrace,
    LogicAnalyzer,
    /// A list, as the newer ones are.
    RomTable,
    /// Who defined it, and its number there.
    Other(Designer, u16),
}

const ARCHITECTURES: [(u16, Architecture); 22] = [
    (0x0A00, Architecture::Ras),
    (0x1A01, Architecture::InstrumentationTrace),
    (0x1A02, Architecture::Watchpoints),
    (0x1A03, Architecture::FlashPatch),
    (0x2A04, Architecture::DebugV8M),
    (0x6A05, Architecture::DebugV8R),
    (0x0A10, Architecture::Sampling),
    (0x4A13, Architecture::EmbeddedTrace),
    (0x1A14, Architecture::CrossTrigger),
    (0x6A15, Architecture::DebugV8A),
    (0x7A15, Architecture::DebugV81A),
    (0x8A15, Architecture::DebugV82A),
    (0x2A16, Architecture::Performance),
    (0x0A17, Architecture::MemoryPort),
    (0x0A27, Architecture::JtagPort),
    (0x0A31, Architecture::TraceRouter),
    (0x0A37, Architecture::PowerRequests),
    (0x0A47, Architecture::UnknownPort),
    (0x0A50, Architecture::SerialTrace),
    (0x0A63, Architecture::SystemTrace),
    (0x0A75, Architecture::LogicAnalyzer),
    (0x0AF7, Architecture::RomTable),
];

impl Architecture {
    /// Nothing when the part does not say it.
    pub fn new(word: u32) -> Option<Self> {
        if word >> 20 & 1 == 0 {
            return None;
        }
        let designer = Designer((word >> 21) as u16);
        let number = word as u16;
        let known = ARCHITECTURES.iter().find(|(other, _)| designer == Designer::ARM && *other == number);
        Some(known.map_or(Self::Other(designer, number), |(_, architecture)| *architecture))
    }
}

impl Component {
    /// Nothing when these words are not those of a part.
    fn new(words: &[u32; WORDS.len()]) -> Option<Self> {
        let [who_0, who_1, who_2, who_3, who_4, mark_0, mark_1, mark_2, mark_3, architecture] = *words;
        let marks = [mark_0 & 0xFF, mark_1 & 0x0F, mark_2 & 0xFF, mark_3 & 0xFF];
        if marks != [0x0D, 0x00, 0x05, 0xB1] {
            return None;
        }
        Some(Self {
            designer: Designer(((who_4 & 0x0F) << 7 | (who_2 & 7) << 4 | who_1 >> 4 & 0x0F) as u16),
            number: ((who_1 & 0x0F) << 8 | who_0 & 0xFF) as u16,
            revision: (who_2 >> 4) as u8 & 0x0F,
            modified: who_3 as u8 & 0x0F,
            corrected: (who_3 >> 4) as u8 & 0x0F,
            size: (who_4 >> 4) as u8 & 0x0F,
            class: match mark_1 >> 4 & 0x0F {
                0x0 => Class::Verification,
                0x1 => Class::RomTable,
                0x9 => Class::CoreSight(Architecture::new(architecture)),
                0xB => Class::PeripheralTest,
                0xD => Class::Dess,
                0xE => Class::Generic,
                0xF => Class::System,
                other => Class::Other(other as u8),
            },
        })
    }

    /// Whether it has entries to go through.
    pub fn is_list(&self) -> bool {
        matches!(self.class, Class::RomTable | Class::CoreSight(Some(Architecture::RomTable)))
    }

    /// Its name, when the table has it.
    pub fn part(&self) -> Option<&'static Part> {
        part(self.designer, self.number)
    }
}

/// Reads what is at an address, which ends in twelve zeros. It finds nothing when there is no part there.
#[derive(Clone, Debug)]
pub struct Look {
    address: u32,
    words: [u32; WORDS.len()],
    /// How many were asked for.
    asked: usize,
}

impl Look {
    pub const fn new(address: u32) -> Self {
        Self { address: address & !0xFFF, words: [0; WORDS.len()], asked: 0 }
    }

    pub fn next(&mut self, word: u32) -> Want<Option<Component>> {
        if let Some(place) = self.asked.checked_sub(1).and_then(|last| self.words.get_mut(last)) {
            *place = word;
        }
        let is_core_sight = self.words[6] >> 4 & 0x0F == 9;
        let count = if self.asked >= EVERY_PART && !is_core_sight { EVERY_PART } else { WORDS.len() };
        match WORDS[..count].get(self.asked) {
            Some(&offset) => {
                self.asked += 1;
                Want::Read(self.address | u32::from(offset))
            }
            None => {
                self.asked = WORDS.len() + 1;
                Want::Done(Component::new(&self.words))
            }
        }
    }
}

/// Where this entry of a list is. The first one is 0.
pub const fn entry_address(list: u32, place: u16) -> u32 {
    (list & !0xFFF).wrapping_add(place as u32 * 4)
}

/// One entry of a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// What is there begins at this address.
    At(u32),
    /// The chip that the list was made for has something there, and this one does not.
    Missing,
    /// The list is over.
    End,
}

impl Entry {
    /// The word at [`entry_address`], in the list at `list`.
    pub const fn new(list: u32, word: u32) -> Self {
        match word {
            0 => Self::End,
            _ if word & 1 == 0 => Self::Missing,
            // It is so far from the list, also backwards.
            _ => Self::At((list & !0xFFF).wrapping_add(word & !0xFFF)),
        }
    }
}
