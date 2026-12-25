// SPDX-License-Identifier: GPL-3.0-only

//! The cards that turn the phase: Idteck, Indala, Keri and Honeywell Nexwatch.

use oxiflipper_signal::bits;

use super::{Bytes, Check};
use crate::code::{Code, even_parity, odd_parity};

/// Gathers bits that a maker mixed up. The first place has the highest bit.
fn gather(data: &[u8], places: &[u8]) -> u64 {
    places.iter().fold(0, |number, place| number << 1 | bits::read(data, (*place).into(), 1))
}

fn scatter(data: &mut [u8], places: &[u8], number: u64) {
    for (place, shift) in places.iter().zip((0..places.len()).rev()) {
        bits::write(data, (*place).into(), 1, number >> shift & 1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Idteck {
    /// The same in every card, so upstream always sends it as [`MARK`](Self::MARK), whatever a file says.
    pub mark: u32,
    pub number: u32,
}

impl Idteck {
    pub const MARK: u32 = 0x4944_544B;

    pub(super) fn read(data: &Bytes) -> Self {
        Self { mark: bits::read(data, 0, 32) as u32, number: bits::read(data, 32, 32) as u32 }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        bits::write(data, 0, 32, self.mark.into());
        bits::write(data, 32, 32, self.number.into());
    }
}

pub(super) fn close_idteck(data: &Bytes, code: &mut Code) {
    code.set(0, 32, Idteck::MARK.into());
    code.set(32, 32, bits::read(data, 32, 32));
}

pub(super) fn open_idteck(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 64, code.get(0, 64));
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Indala26 {
    pub facility: u8,
    pub number: u16,
}

impl Indala26 {
    const FACILITY: [u8; 8] = [24, 16, 11, 14, 15, 20, 6, 25];
    const NUMBER: [u8; 16] = [9, 12, 10, 7, 19, 3, 2, 18, 13, 0, 4, 21, 23, 26, 17, 8];
    const PARITIES: [u8; 2] = [1, 5];
    const CHECKSUM: [u8; 2] = [27, 28];

    pub(super) fn read(data: &Bytes) -> Self {
        Self { facility: gather(data, &Self::FACILITY) as u8, number: gather(data, &Self::NUMBER) as u16 }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        scatter(data, &Self::FACILITY, self.facility.into());
        scatter(data, &Self::NUMBER, self.number.into());
        scatter(data, &Self::PARITIES, self.parities());
        scatter(data, &Self::CHECKSUM, self.checksum());
    }

    fn parities(&self) -> u64 {
        let both = u64::from(self.facility) << 16 | u64::from(self.number);
        even_parity(both >> 12) << 1 | odd_parity(both & 0xFFF)
    }

    /// Two bits that differ, the second being the parity of some bits of the number.
    fn checksum(&self) -> u64 {
        0b10 >> even_parity(u64::from(self.number) & 0b0101_0011_0110_0101)
    }

    pub(super) fn has_parity(data: &Bytes) -> bool {
        gather(data, &Self::PARITIES) == Self::read(data).parities()
    }

    pub(super) fn check(data: &Bytes) -> Check {
        Check { found: gather(data, &Self::CHECKSUM) as u16, right: Self::read(data).checksum() as u16 }
    }
}

pub(super) fn close_indala(data: &Bytes, code: &mut Code) {
    code.set(0, 33, 0xA000_0000 << 1 | 1);
    code.set(33, 22, bits::read(data, 0, 22));
    code.set(55, 5, bits::read(data, 22, 5));
    code.set(62, 2, bits::read(data, 27, 2));
}

pub(super) fn open_indala(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 22, code.get(33, 22));
    bits::write(data, 22, 5, code.get(55, 5));
    bits::write(data, 27, 2, code.get(62, 2));
    code.get(60, 2) == 0
}

/// The first of the 32 bits is always a one and no part of any number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Keri {
    /// The other 31 bits, as one number.
    pub id: u32,
}

/// What a reader of Keri finds in the bits of a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeriNumbers {
    /// Five bits.
    pub facility: u8,
    /// 22 bits.
    pub number: u32,
}

impl Keri {
    const FACILITY: [u8; 5] = [7, 9, 13, 1, 18];
    const NUMBER: [u8; 22] = [21, 25, 6, 8, 20, 23, 14, 4, 27, 26, 12, 15, 2, 19, 16, 22, 24, 11, 3, 5, 10, 17];

    pub(super) fn read(data: &Bytes) -> Self {
        Self { id: bits::read(data, 1, 31) as u32 }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        bits::write(data, 0, 32, (1 << 31 | self.id).into());
        self.id >> 31 == 0
    }

    pub fn numbers(&self) -> KeriNumbers {
        let data = self.id.to_be_bytes();
        let facility = gather(&data, &Self::FACILITY) as u8;
        KeriNumbers { facility, number: gather(&data, &Self::NUMBER) as u32 }
    }

    /// None when a number does not fit.
    ///
    /// The last four bits are in no number. Upstream does not know what they are. That one of them is always a one, and
    /// the last two are a parity of the others, was read in Proxmark3, `client/src/cmdlfkeri.c`, which is not sure either.
    pub fn of(numbers: KeriNumbers) -> Option<Self> {
        let KeriNumbers { facility, number } = numbers;
        if facility >> Self::FACILITY.len() != 0 || number >> Self::NUMBER.len() != 0 {
            return None;
        }
        let mut data = 0x8000_0008_u32.to_be_bytes();
        scatter(&mut data, &Self::FACILITY, facility.into());
        scatter(&mut data, &Self::NUMBER, number.into());
        // The first bit is in no parity.
        let id = u32::from_be_bytes(data) & !(1 << 31);
        let parity = (4..32).step_by(2).fold(1, |parity, at| parity ^ id >> at & 0b11);
        Some(Self { id: id | parity })
    }
}

pub(super) fn close_keri(data: &Bytes, code: &mut Code) {
    code.set(0, 33, 0xE000_0000 << 1 | 1);
    code.set(33, 31, bits::read(data, 1, 31));
}

pub(super) fn open_keri(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 32, code.get(32, 32));
    true
}

/// Which of the names it is sold under a card has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NexwatchKind {
    Quadrakey,
    Nexkey,
    Honeywell,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nexwatch {
    pub number: u32,
    /// Four bits.
    pub mode: u8,
    /// None when the checksum is that of no kind that is known.
    pub kind: Option<NexwatchKind>,
}

impl NexwatchKind {
    pub const ALL: [Self; 3] = [Self::Quadrakey, Self::Nexkey, Self::Honeywell];

    /// What the checksum starts from.
    const fn magic(self) -> u8 {
        match self {
            Self::Quadrakey => 0xBE,
            Self::Nexkey => 0x88,
            Self::Honeywell => 0x86,
        }
    }
}

impl Nexwatch {
    /// Every fourth bit makes a byte.
    const NUMBER: [u8; 32] = [
        0, 4, 8, 12, 16, 20, 24, 28, 1, 5, 9, 13, 17, 21, 25, 29, 2, 6, 10, 14, 18, 22, 26, 30, 3, 7, 11, 15, 19, 23,
        27, 31,
    ];

    pub(super) fn read(data: &Bytes) -> Self {
        let number = gather(&data[1..5], &Self::NUMBER) as u32;
        let kind = NexwatchKind::ALL.into_iter().find(|kind| checksum(*kind, number, data[5] & 0xF) == data[6]);
        Self { number, mode: data[5] >> 4, kind }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        scatter(&mut data[1..5], &Self::NUMBER, self.number.into());
        data[5] = self.mode << 4;
        data[5] |= parity(data);
        if let Some(kind) = self.kind {
            data[6] = checksum(kind, self.number, data[5] & 0xF);
        }
        self.mode < 0x10 && Self::read(data) == *self
    }

    pub(super) fn has_parity(data: &Bytes) -> bool {
        data[5] & 0xF == parity(data)
    }
}

/// All the digits of the number and the mode together, with the first and the last bit in each other's place.
fn parity(data: &Bytes) -> u8 {
    let digits = data[1..5].iter().fold(data[5] & 0xF0, |sum, byte| sum ^ byte);
    let digit = (digits >> 4 ^ digits) & 0xF;
    digit & 0b0110 | digit >> 3 | (digit & 1) << 3
}

fn checksum(kind: NexwatchKind, number: u32, parity: u8) -> u8 {
    let [first, rest @ ..] = number.to_be_bytes();
    let parity = parity.reverse_bits() >> 4;
    let sum = rest.into_iter().chain([kind.magic(), parity]).fold(first, u8::wrapping_sub);
    sum.reverse_bits()
}

pub(super) fn close_nexwatch(data: &Bytes, code: &mut Code) {
    code.set(0, 8, 0x56);
    code.set(32, 64, bits::read(data, 0, 64));
}

pub(super) fn open_nexwatch(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 64, code.get(32, 64));
    Nexwatch::has_parity(data)
}
