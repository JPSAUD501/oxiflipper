// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::bits;

use crate::Protocol;

/// The bits that a card sends again and again. The first one sent is bit 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Code([u8; Self::LONGEST / 8]);

impl Code {
    const LONGEST: usize = 224;
    pub const EMPTY: Self = Self([0; Self::LONGEST / 8]);

    pub fn get(&self, from: usize, count: u32) -> u64 {
        bits::read(&self.0, from, count)
    }

    pub fn set(&mut self, from: usize, count: u32, number: u64) {
        bits::write(&mut self.0, from, count, number);
    }

    pub fn byte(&self, from: usize) -> u8 {
        self.get(from, 8) as u8
    }

    /// 32 bits, as the chip of a blank keeps them.
    pub fn word(&self, index: usize) -> u32 {
        self.get(32 * index, 32) as u32
    }

    pub fn is_set(&self, at: usize) -> bool {
        self.get(at, 1) == 1
    }

    /// Reads bits that are sent twice, the second time turned around: 01 is a 0 and 10 is a 1. None when some are not.
    pub fn read_pairs<const SIZE: usize>(&self, from: usize, count: usize) -> Option<[u8; SIZE]> {
        let mut data = [0; SIZE];
        for at in 0..count {
            let pair = self.get(from + 2 * at, 2);
            if pair != 0b01 && pair != 0b10 {
                return None;
            }
            bits::write(&mut data, at, 1, pair >> 1);
        }
        Some(data)
    }

    pub fn write_pairs(&mut self, from: usize, count: usize, data: &[u8]) {
        for at in 0..count {
            self.set(from + 2 * at, 2, 1 << bits::read(data, at, 1));
        }
    }
}

/// Whether the number of ones is odd, as the bit that makes it even.
pub(crate) const fn even_parity(number: u64) -> u64 {
    number.count_ones() as u64 & 1
}

pub(crate) const fn odd_parity(number: u64) -> u64 {
    even_parity(number) ^ 1
}

/// How bits become a signal. The numbers are cycles of the field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Line {
    /// Each half of a bit has another level, and the first one is the level of the bit.
    Manchester { half: u8 },
    /// The level changes with every bit, and also inside of those that are `split`.
    Biphase { half: u8, split: bool },
    /// 0 is waves of 8 cycles and 1 is waves of 10, for as long as a bit takes.
    Fsk { bit: u8 },
    /// Waves of two cycles. Their phase turns where a bit differs from the one before.
    Psk,
    /// The level of the bit.
    Direct { bit: u8 },
}

impl Line {
    /// How many a bit takes.
    pub const fn cycles(self) -> u32 {
        match self {
            Self::Manchester { half } | Self::Biphase { half, .. } => 2 * half as u32,
            Self::Fsk { bit } | Self::Direct { bit } => bit as u32,
            Self::Psk => 32,
        }
    }
}

/// What tells the code of a protocol from the others.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub line: Line,
    /// How many bits come before the first one comes again.
    pub round: u8,
    /// The bits that every code starts with, and how many they are.
    pub start: u64,
    pub start_bits: u8,
    /// How many of those have to come again after the code. Upstream asks for it where little else adds up.
    pub again: u8,
}

/// Looked up with each bit that is heard.
static SHAPES: [Shape; Protocol::ALL.len()] = {
    let mut shapes = [Protocol::ALL[0].describe(); Protocol::ALL.len()];
    let mut at = 0;
    while at < shapes.len() {
        shapes[at] = Protocol::ALL[at].describe();
        at += 1;
    }
    shapes
};

impl Protocol {
    pub(crate) fn shape(self) -> &'static Shape {
        &SHAPES[self as usize]
    }

    const fn describe(self) -> Shape {
        let (line, round, start, start_bits, again) = match self {
            Self::Em4100 => (Line::Manchester { half: 32 }, 64, 0x1FF, 9, 9),
            Self::Em4100Rf32 => (Line::Manchester { half: 16 }, 64, 0x1FF, 9, 9),
            Self::Em4100Rf16 => (Line::Manchester { half: 8 }, 64, 0x1FF, 9, 9),
            Self::Electra => (Line::Manchester { half: 32 }, 128, 0x1FF, 9, 0),
            Self::H10301 => (Line::Fsk { bit: 50 }, 96, 0x1D, 8, 0),
            Self::Idteck => (Line::Psk, 64, 0x4944_544B, 32, 32),
            Self::Indala26 => (Line::Psk, 64, 0xA000_0000 << 1 | 1, 33, 33),
            Self::IoProx => (Line::Fsk { bit: 64 }, 64, 1, 10, 0),
            Self::Awid => (Line::Fsk { bit: 50 }, 96, 1, 8, 8),
            Self::FdxA => (Line::Fsk { bit: 50 }, 96, 0x551D, 16, 16),
            Self::FdxB => (Line::Biphase { half: 16, split: false }, 128, 1 << 10, 11, 11),
            Self::HidProx => (Line::Fsk { bit: 50 }, 96, 0x1D, 8, 8),
            Self::HidExtended => (Line::Fsk { bit: 50 }, 192, 0x1D, 8, 8),
            Self::Pyramid => (Line::Fsk { bit: 50 }, 128, 0x00_0101, 24, 16),
            Self::Viking => (Line::Manchester { half: 16 }, 64, 0xF2_0000, 24, 24),
            Self::Jablotron => (Line::Biphase { half: 32, split: false }, 64, 0xFFFF, 16, 16),
            Self::Paradox => (Line::Fsk { bit: 50 }, 96, 0x0F, 8, 8),
            Self::PacStanley => (Line::Direct { bit: 32 }, 128, 0xFF << 11 | 0b001_0000_0010, 19, 8),
            Self::Keri => (Line::Psk, 64, 0xE000_0000 << 1 | 1, 33, 33),
            Self::Gallagher => (Line::Manchester { half: 16 }, 96, 0x7FEA, 16, 16),
            Self::Nexwatch => (Line::Psk, 96, 0x56 << 32, 40, 32),
            Self::RadioKey => (Line::Manchester { half: 20 }, 96, 0b0111_1111_1100, 12, 0),
            Self::GProx2 => (Line::Biphase { half: 32, split: true }, 96, 0b11_1110, 6, 0),
            Self::Noralsy => (Line::Manchester { half: 16 }, 96, 0xBB0, 12, 0),
            Self::InstaFob => (Line::Manchester { half: 16 }, 224, 0x0010_7060, 32, 0),
        };
        Shape { line, round, start, start_bits, again }
    }
}
