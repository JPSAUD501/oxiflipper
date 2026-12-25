// SPDX-License-Identifier: GPL-3.0-only

//! EM4100 and Electra. That Electra is an EM4100 with something behind it, and what can be behind it, was found by
//! Leptoptilos, whose decoder for Momentum is Copyright (C) 2024 Leptoptilos <leptoptilos@icloud.com>.

use super::Bytes;
use crate::Protocol;
use crate::code::{Code, even_parity};

/// How many cycles of the field a bit of an EM4100 takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clock {
    Rf64,
    Rf32,
    Rf16,
}

/// What the keys of Electra that are known send behind the EM4100 part. The first two bytes are what the door looks at,
/// and the third one fills the rest, for whoever makes a key from its number.
pub const ELECTRA_ENDINGS: [[u8; 3]; 3] = [[0x7E, 0x71, 0xAA], [0x7E, 0x71, 0x00], [0x00, 0x30, 0xAA]];

/// The numbers that are printed on these cards are parts of the same 40 bits, and which part differs between shops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Em4100 {
    /// The first two bytes, the maker or the version of the card. Most readers leave them out.
    pub prefix: u16,
    pub facility: u8,
    pub number: u16,
}

impl Em4100 {
    /// The 24 bits that are printed with eight digits.
    pub const fn short(&self) -> u32 {
        (self.facility as u32) << 16 | self.number as u32
    }

    /// The 32 bits that are printed with ten digits.
    pub const fn long(&self) -> u32 {
        (self.prefix as u32 & 0xFF) << 24 | self.short()
    }

    pub(super) fn read(data: &Bytes) -> Self {
        Self {
            prefix: u16::from_be_bytes([data[0], data[1]]),
            facility: data[2],
            number: u16::from_be_bytes([data[3], data[4]]),
        }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        data[..2].copy_from_slice(&self.prefix.to_be_bytes());
        data[2] = self.facility;
        data[3..5].copy_from_slice(&self.number.to_be_bytes());
    }
}

impl Clock {
    pub(super) const fn protocol(self) -> Protocol {
        match self {
            Self::Rf64 => Protocol::Em4100,
            Self::Rf32 => Protocol::Em4100Rf32,
            Self::Rf16 => Protocol::Em4100Rf16,
        }
    }
}

const ROWS: usize = 10;

/// Nine ones, ten rows of four bits with their parity, the parity of each column, and a zero.
pub(super) fn close(data: &Bytes, code: &mut Code) {
    code.set(0, 9, 0x1FF);
    let mut columns = 0;
    for row in 0..ROWS {
        let nibble = u64::from(data[row / 2] >> (4 - row % 2 * 4) & 0xF);
        columns ^= nibble;
        code.set(9 + 5 * row, 5, nibble << 1 | even_parity(nibble));
    }
    code.set(59, 5, columns << 1);
}

pub(super) fn open(code: &Code, data: &mut Bytes) -> bool {
    for row in 0..ROWS {
        data[row / 2] = data[row / 2] << 4 | code.get(9 + 5 * row, 4) as u8;
    }
    let mut expected = Code::EMPTY;
    close(data, &mut expected);
    expected.get(0, 64) == code.get(0, 64)
}

/// The second half has three bytes that differ, and the last of them again to the end.
pub(super) fn close_electra(data: &Bytes, code: &mut Code) {
    close(data, code);
    for at in 0..8 {
        code.set(64 + 8 * at, 8, data[5 + at.min(2)].into());
    }
}

pub(super) fn open_electra(code: &Code, data: &mut Bytes) -> bool {
    // An EM4100 card sends its own start there.
    let is_em4100 = code.get(64, 9) == 0x1FF;
    let is_filled = (3..8).all(|at| code.byte(64 + 8 * at) == code.byte(80));
    if is_em4100 || !is_filled || !open(code, data) {
        return false;
    }
    data[5..8].copy_from_slice(&[code.byte(64), code.byte(72), code.byte(80)]);
    true
}
