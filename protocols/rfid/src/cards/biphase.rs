// SPDX-License-Identifier: GPL-3.0-only

//! The cards whose level changes with every bit: FDX-B, Jablotron and Guardall G-Prox II.

use oxiflipper_signal::{Crc, bits};

use super::{Bytes, open_whole};
use crate::code::{Code, odd_parity};
use crate::wiegand::{Format, Numbers, Wiegand};

/// The chip of an animal, as ISO 11784 has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FdxB {
    /// A number of ISO 3166, or from 900 on that of a maker. Ten bits.
    pub country: u16,
    /// The number that the country or the maker gave. 38 bits.
    pub national: u64,
    pub is_animal: bool,
    /// Whether there is more behind the number.
    pub has_data: bool,
    /// Whether that is for a reader that can do more than ISO 11785 asks for.
    pub is_advanced: bool,
    /// Five bits that the standard keeps for later.
    pub reserved: u8,
    /// Five bits that a country uses as it wants.
    pub user: u8,
    /// How often the chip was replaced. Three bits.
    pub replacement: u8,
    /// The 24 bits behind the number, the first one sent being the lowest.
    pub extra: u32,
}

/// A temperature, in steps of 0.2 °F from 74 °F on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Temperature(pub u8);

impl Temperature {
    /// In hundredths of a degree Fahrenheit.
    pub const fn fahrenheit(self) -> i32 {
        7400 + 20 * self.0 as i32
    }

    /// In hundredths of a degree Celsius, rounded.
    pub const fn celsius(self) -> i32 {
        ((self.fahrenheit() - 3200) * 10 + 9) / 18
    }
}

impl FdxB {
    pub(super) fn read(data: &Bytes) -> Self {
        let backward = |from, count| bits::reversed(bits::read(data, from, count), count);
        let is_set = |at| bits::read(data, at, 1) == 1;
        Self {
            country: backward(38, 10) as u16,
            national: backward(0, 38),
            is_animal: is_set(63),
            has_data: is_set(48),
            is_advanced: is_set(49),
            reserved: bits::read(data, 50, 5) as u8,
            user: bits::read(data, 55, 5) as u8,
            replacement: bits::read(data, 60, 3) as u8,
            extra: backward(64, 24) as u32,
        }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        bits::write(data, 0, 38, bits::reversed(self.national, 38));
        bits::write(data, 38, 10, bits::reversed(self.country.into(), 10));
        bits::write(data, 48, 1, self.has_data.into());
        bits::write(data, 49, 1, self.is_advanced.into());
        bits::write(data, 50, 5, self.reserved.into());
        bits::write(data, 55, 5, self.user.into());
        bits::write(data, 60, 3, self.replacement.into());
        bits::write(data, 63, 1, self.is_animal.into());
        bits::write(data, 64, 24, bits::reversed(self.extra.into(), 24));
        Self::read(data) == *self
    }

    /// Some chips measure it and send it behind the number. None when what is there does not add up as one.
    pub fn temperature(&self) -> Option<Temperature> {
        let steps = self.extra as u8;
        (u64::from(self.extra >> 8 & 0xF) == odd_parity(steps.into())).then_some(Temperature(steps))
    }
}

const FDX_B_CRC: Crc = Crc { width: 16, polynomial: 0x1021, start: 0, is_reflected: false, flip: 0 };

/// A one, ten zeros, and thirteen bytes with a one before each, so that ten zeros come nowhere else. The ninth and the
/// tenth byte are the checksum of those before them.
pub(super) fn close_fdx_b(data: &Bytes, code: &mut Code) {
    let [high, low] = FDX_B_CRC.of(&data[..8]).to_be_bytes();
    code.set(0, 11, 1 << 10);
    for (at, byte) in data[..8].iter().copied().chain([high, low]).chain(data[8..11].iter().copied()).enumerate() {
        code.set(11 + 9 * at, 9, 1 << 8 | u64::from(byte));
    }
}

pub(super) fn open_fdx_b(code: &Code, data: &mut Bytes) -> bool {
    for (at, byte) in data[..11].iter_mut().enumerate() {
        let group = if at < 8 { at } else { at + 2 };
        *byte = code.byte(12 + 9 * group);
    }
    let is_framed = (0..13).all(|group| code.is_set(11 + 9 * group));
    is_framed && [code.byte(84), code.byte(93)] == FDX_B_CRC.of(&data[..8]).to_be_bytes()
}

/// The key of an alarm.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Jablotron {
    /// Ten digits of four bits.
    pub digits: u64,
}

impl Jablotron {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { digits: bits::read(data, 0, 40) }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        bits::write(data, 0, 40, self.digits);
        self.digits >> 40 == 0
    }

    /// The digits as one number.
    pub fn number(&self) -> u64 {
        (0..10).rev().fold(0, |number, digit| number * 10 + (self.digits >> (4 * digit) & 0xF))
    }
}

pub(super) fn close_jablotron(data: &Bytes, code: &mut Code) {
    code.set(0, 16, 0xFFFF);
    code.set(16, 40, bits::read(data, 0, 40));
    code.set(56, 8, (data[..5].iter().copied().fold(0, u8::wrapping_add) ^ 0x3A).into());
}

pub(super) fn open_jablotron(code: &Code, data: &mut Bytes) -> bool {
    bits::write(data, 0, 40, code.get(16, 40));
    let mut expected = Code::EMPTY;
    close_jablotron(data, &mut expected);
    expected.byte(56) == code.byte(56)
}

/// Its bytes are mixed with one of them, so that cards with near numbers look nothing alike.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GProx2 {
    /// What the others are mixed with.
    pub key: u8,
    /// Two bits. How they follow from the others is not known, to upstream or to Proxmark3.
    pub check: u8,
    /// Sixteen bits. Most cards have 256.
    pub profile: u16,
    pub length: u8,
    /// None when there is no place for that many bits, or when the bits are missing that every card has between the
    /// others.
    pub wiegand: Option<Wiegand>,
}

impl GProx2 {
    /// What every card starts with.
    const START: u64 = 0b11_1110;

    /// The byte that the others are mixed with, and those.
    fn unmix(data: &Bytes) -> [u8; 9] {
        let mut sent = [0; 9];
        // Four bits and a zero, from behind the six of the start on. Each byte has its lowest bit first.
        for nibble in 0..18 {
            bits::write(&mut sent, 4 * nibble, 4, bits::read(data, 6 + 5 * nibble, 4));
        }
        let key = sent[0].reverse_bits();
        core::array::from_fn(|at| if at == 0 { key } else { sent[at].reverse_bits() ^ key })
    }

    pub(super) fn read(data: &Bytes) -> Self {
        let plain = Self::unmix(data);
        let length = plain[1] >> 2;
        let is_framed =
            bits::read(data, 0, 6) == Self::START && (10..96).step_by(5).all(|at| bits::read(data, at, 1) == 0);
        let wiegand =
            (is_framed && length <= 40).then(|| Wiegand::new(length, bits::read(&plain, 32, length.into()))).flatten();
        Self {
            key: plain[0],
            check: plain[1] & 0b11,
            profile: u16::from_be_bytes([plain[2], plain[3]]),
            length,
            wiegand,
        }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        let Some(wiegand) = self.wiegand else { return false };
        let [high, low] = self.profile.to_be_bytes();
        let mut plain = [0, self.length << 2 | self.check, high, low, 0, 0, 0, 0, 0];
        bits::write(&mut plain, 32, self.length.into(), wiegand.bits());
        let sent = plain.map(|byte| (byte ^ self.key).reverse_bits());
        bits::write(data, 0, 6, Self::START);
        for nibble in 0..18 {
            bits::write(data, 6 + 5 * nibble, 5, bits::read(&sent, 4 * nibble, 4) << 1);
        }
        Self::read(data) == *self
    }

    /// The numbers that are on the card, for the two lengths whose parity is known. A reader takes no others.
    pub fn numbers(&self) -> Option<Numbers> {
        let wiegand = self.wiegand?;
        match self.length {
            26 => Some(wiegand.numbers((1, 8), (9, 16))),
            // Between the two are four bits that are in neither.
            36 => Some(wiegand.numbers((1, 14), (19, 16))),
            _ => None,
        }
    }

    pub(super) fn has_parity(&self) -> Option<bool> {
        let wiegand = self.wiegand?;
        match self.length {
            26 => Some(Format::H10301.read(&wiegand).is_some()),
            36 => Some(wiegand.has_halves()),
            _ => None,
        }
    }
}

pub(super) fn open_gprox(code: &Code, data: &mut Bytes) -> bool {
    open_whole(code, data);
    GProx2::read(data).has_parity() == Some(true)
}
