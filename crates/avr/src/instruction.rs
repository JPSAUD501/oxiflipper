// SPDX-License-Identifier: GPL-3.0-only

//! What an AVR understands while RESET is held: four bytes each, and the fourth that comes back is the answer. They are
//! in the chapter "Serial Programming Instruction set" of each datasheet, and in the application note AVR910.

use crate::{Fuse, LONGEST_EXCHANGE, Memory};

pub type Instruction = [u8; 4];

pub const ENTER: Instruction = [0xAC, ENTERED, 0, 0];
/// The chip sends each byte back that it takes. When this one is in the third place, the two count bits together.
pub const ENTERED: u8 = 0x53;
pub const ERASE: Instruction = [0xAC, 0x80, 0, 0];

pub const fn signature(at: u8) -> Instruction {
    [0x30, 0, at, 0]
}

/// The bits 16 and up of the address of a word.
pub const fn segment(segment: u8) -> Instruction {
    [0x4D, 0, segment, 0]
}

/// Only the lowest bits of the address are in it, those of a word in the flash and those of a byte in the EEPROM.
pub const fn read(memory: Memory, at: u32) -> Instruction {
    match memory {
        Memory::Flash => {
            let [_, _, high, low] = (at >> 1).to_be_bytes();
            [0x20 | half(at), high, low, 0]
        }
        Memory::Eeprom => {
            let [_, _, high, low] = at.to_be_bytes();
            [0xA0, high, low, 0xFF]
        }
    }
}

/// In the flash of a chip with pages, it is only kept for [`commit`].
pub const fn write(memory: Memory, at: u32, value: u8) -> Instruction {
    match memory {
        Memory::Flash => {
            let [_, _, high, low] = (at >> 1).to_be_bytes();
            [0x40 | half(at), high, low, value]
        }
        Memory::Eeprom => {
            let [_, _, high, low] = at.to_be_bytes();
            [0xC0, high, low, value]
        }
    }
}

/// Writes the page with this byte to the flash.
pub const fn commit(at: u32) -> Instruction {
    let [_, _, high, low] = (at >> 1).to_be_bytes();
    [0x4C, high, low, 0]
}

/// Bit 3 is the high byte of a word.
const fn half(at: u32) -> u8 {
    ((at & 1) as u8) << 3
}

pub const fn read_fuse(fuse: Fuse) -> Instruction {
    match fuse {
        Fuse::Low => [0x50, 0x00, 0, 0],
        Fuse::High => [0x58, 0x08, 0, 0],
        Fuse::Extended => [0x50, 0x08, 0, 0],
        Fuse::Lock => [0x58, 0x00, 0, 0],
    }
}

pub const fn write_fuse(fuse: Fuse, value: u8) -> Instruction {
    let which = match fuse {
        Fuse::Low => 0xA0,
        Fuse::High => 0xA8,
        Fuse::Extended => 0xA4,
        Fuse::Lock => 0xE0,
    };
    [0xAC, which, 0, value]
}

/// As many instructions as go in one step.
#[derive(Clone, Debug)]
pub struct Batch {
    bytes: [u8; LONGEST_EXCHANGE],
    length: usize,
}

impl Batch {
    pub const MOST: usize = LONGEST_EXCHANGE / 4;

    pub const fn new() -> Self {
        Self { bytes: [0; LONGEST_EXCHANGE], length: 0 }
    }

    /// Takes the place of what was in it. What does not fit is left out.
    pub fn fill(&mut self, instructions: impl IntoIterator<Item = Instruction>) {
        self.length = 0;
        for (place, instruction) in self.bytes.as_chunks_mut().0.iter_mut().zip(instructions) {
            *place = instruction;
            self.length += 4;
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

/// The answer to one instruction of a step. A wire with nobody on it is high.
pub fn answer(heard: &[u8], at: usize) -> u8 {
    heard.get(4 * at + 3).copied().unwrap_or(0xFF)
}
