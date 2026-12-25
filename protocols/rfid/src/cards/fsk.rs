// SPDX-License-Identifier: GPL-3.0-only

//! The other cards that change their frequency: Kantech ioProx, AWID and Farpointe Pyramid.

use oxiflipper_signal::{Crc, bits};

use super::Bytes;
use super::hid::H10301;
use crate::code::{Code, odd_parity};
use crate::wiegand::{Format, Numbers, Wiegand};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IoProx {
    pub facility: u8,
    pub version: u8,
    pub number: u16,
}

impl IoProx {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { facility: data[0], version: data[1], number: u16::from_be_bytes([data[2], data[3]]) }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        data[..2].copy_from_slice(&[self.facility, self.version]);
        data[2..4].copy_from_slice(&self.number.to_be_bytes());
    }
}

/// Nine zeros, a byte that is always the same, the four bytes of the card and one more that all of them add up with to
/// 255. There is a one behind each, and another at the end.
pub(super) fn close_ioprox(data: &Bytes, code: &mut Code) {
    let sent = [0xF0, data[0], data[1], data[2], data[3]];
    let check = !sent.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
    for (at, byte) in sent.into_iter().chain([check]).enumerate() {
        code.set(9 + 9 * at, 9, u64::from(byte) << 1 | 1);
    }
    code.set(63, 1, 1);
}

pub(super) fn open_ioprox(code: &Code, data: &mut Bytes) -> bool {
    let is_framed = (17..=62).step_by(9).chain([63]).all(|at| code.is_set(at));
    let sum = (1..=6).fold(0_u8, |sum, at| sum.wrapping_add(code.byte(9 * at)));
    for (at, byte) in data[..4].iter_mut().enumerate() {
        *byte = code.byte(18 + 9 * at);
    }
    is_framed && sum == 0xFF
}

/// A card with a length and that many bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Awid {
    pub length: u8,
    /// None when there is no format of that length, so no reader takes the card.
    pub wiegand: Option<Wiegand>,
}

impl Awid {
    const LENGTHS: [u8; 5] = [26, 34, 36, 37, 50];
    /// How many bits there is place for, whatever the length.
    const ROOM: u8 = 58;

    pub(super) fn read(data: &Bytes) -> Self {
        let length = data[0];
        let is_known = Self::LENGTHS.contains(&length);
        let wiegand = is_known.then(|| Wiegand::new(length, bits::read(data, 8, length.into()))).flatten();
        Self { length, wiegand }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        data[0] = self.length;
        let Some(wiegand) = self.wiegand else { return false };
        bits::write(data, 8, self.length.into(), wiegand.bits());
        Self::read(data) == *self
    }

    pub(super) fn correct(data: &mut Bytes) {
        if Self::read(data).wiegand.is_none() {
            data[0] = Format::H10301.length();
        }
    }

    /// The numbers that are on the card. Only the 26 bits have a parity that is known.
    ///
    /// Where they are in the other lengths was read in Proxmark3, `client/src/cmdlfawid.c`. Upstream shows those as hex.
    pub fn numbers(&self) -> Option<Numbers> {
        let wiegand = self.wiegand?;
        let (facility, number) = match self.length {
            26 => ((1, 8), (9, 16)),
            34 => ((1, 8), (9, 24)),
            36 => ((6, 11), (17, 18)),
            37 => ((1, 13), (14, 18)),
            50 => ((1, 16), (17, 32)),
            _ => return None,
        };
        Some(wiegand.numbers(facility, number))
    }

    pub(super) fn has_parity(&self) -> Option<bool> {
        let wiegand = self.wiegand.filter(|wiegand| wiegand.length() == Format::H10301.length())?;
        Some(Format::H10301.read(&wiegand).is_some())
    }
}

/// Every three bits have a fourth, so that the number of ones is odd.
pub(super) fn close_awid(data: &Bytes, code: &mut Code) {
    code.set(0, 8, 1);
    for group in 0..22 {
        let three = bits::read(data, 3 * group, 3);
        code.set(8 + 4 * group, 4, three << 1 | odd_parity(three));
    }
}

pub(super) fn open_awid(code: &Code, data: &mut Bytes) -> bool {
    let mut is_right = true;
    for group in 0..22 {
        let four = code.get(8 + 4 * group, 4);
        is_right &= odd_parity(four) == 0;
        bits::write(data, 3 * group, 3, four >> 1);
    }
    is_right && Awid::read(data).wiegand.is_some()
}

const _: () = assert!(8 + Awid::ROOM as usize == 3 * 22);

/// A card with 26 bits. There are longer ones, and what they mean is not known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pyramid {
    pub facility: u8,
    pub number: u16,
}

impl Pyramid {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { facility: data[1], number: u16::from_be_bytes([data[2], data[3]]) }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        data[..2].copy_from_slice(&[Format::H10301.length(), self.facility]);
        data[2..4].copy_from_slice(&self.number.to_be_bytes());
    }
}

/// Fifteen groups of seven bits with their parity, and a checksum. The bits of the door end where the last group starts,
/// and a one before them tells how many they are.
pub(super) fn close_pyramid(data: &Bytes, code: &mut Code) {
    let Pyramid { facility, number } = Pyramid::read(data);
    let wiegand = H10301 { facility, number }.wiegand().map_or(0, |wiegand| wiegand.bits());
    let sent = ((1 << 26 | wiegand) << 7).to_be_bytes();
    for group in 0..15 {
        // The groups have 105 bits, of which only the last 64 can be anything.
        let seven = if group < 6 { 0 } else { bits::read(&sent, 1 + 7 * (group - 6), 7) };
        code.set(8 + 8 * group, 8, seven << 1 | odd_parity(seven));
    }
    code.set(120, 8, checksum(code).into());
}

pub(super) fn open_pyramid(code: &Code, data: &mut Bytes) -> bool {
    let sent = (0..15).fold(0_u128, |sent, group| sent << 7 | u128::from(code.byte(8 + 8 * group) >> 1));
    // Upstream takes cards whose parity is wrong, inside and out, and so does this: the checksum is over all of it.
    data[0] = Format::H10301.length();
    data[1..4].copy_from_slice(&(sent as u32 >> 8).to_be_bytes()[1..]);
    sent >> 33 == 1 && checksum(code) == code.byte(120)
}

fn checksum(code: &Code) -> u8 {
    const CRC: Crc = Crc { width: 8, polynomial: 0x31, start: 0, is_reflected: true, flip: 0 };
    CRC.of(&core::array::from_fn::<_, 13, _>(|at| code.byte(16 + 8 * at))) as u8
}
