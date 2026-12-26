// SPDX-License-Identifier: GPL-3.0-only

//! Numbers that take as few bytes as they need: seven bits in each byte, the lowest first, and the highest bit says that
//! more come. Upstream's recordings of cards have them.

/// Reads one number after the other, byte by byte.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reader {
    number: u32,
    shift: u8,
}

/// The number has more than 32 bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TooLarge;

impl Reader {
    pub const fn new() -> Self {
        Self { number: 0, shift: 0 }
    }

    /// The number, when this is its last byte.
    pub fn feed(&mut self, byte: u8) -> Result<Option<u32>, TooLarge> {
        let bits = u32::from(byte & 0x7F);
        // Zeros that come after the highest bit are no part of the number.
        if bits != 0 && (self.shift > 28 || bits.leading_zeros() < self.shift.into()) {
            return Err(TooLarge);
        }
        self.number |= bits.checked_shl(self.shift.into()).unwrap_or(0);
        self.shift = self.shift.saturating_add(7);
        if byte & 0x80 != 0 {
            return Ok(None);
        }
        Ok(Some(core::mem::take(self).number))
    }

    /// Whether a number began and its last byte did not come yet.
    pub const fn is_inside(&self) -> bool {
        self.shift > 0
    }
}

/// The bytes of a number, of which there are one to five.
pub fn bytes(number: u32) -> impl Iterator<Item = u8> + Clone {
    core::iter::successors(Some(number), |rest| Some(rest >> 7).filter(|rest| *rest != 0))
        .map(|rest| if rest < 0x80 { rest as u8 } else { rest as u8 | 0x80 })
}

/// What is written for a number with a sign, so that one near zero stays short: 0, -1, 1, -2 are 0, 1, 2, 3.
pub const fn from_signed(number: i32) -> u32 {
    (number << 1 ^ number >> 31) as u32
}

/// The number with a sign that was written as this one.
pub const fn to_signed(number: u32) -> i32 {
    (number >> 1) as i32 ^ -((number & 1) as i32)
}
