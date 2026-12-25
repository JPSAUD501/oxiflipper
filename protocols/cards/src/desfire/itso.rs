// SPDX-License-Identifier: GPL-3.0-only

//! ITSO, of the United Kingdom, as Momentum's `itso.c` reads it.

use oxiflipper_desfire::Memory;

use super::{Id, file};
use crate::bits::bits;
use crate::{Date, Number};

/// The one whose files anybody can read. A card can have [others](super::systems) of ITSO.
pub const APPLICATION: Id = [0x16, 0x02, 0xA0];
pub const FILE: u8 = 0x0F;

const SIZE: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Itso {
    pub number: Number,
    /// The card is good until this day.
    pub expires: Date,
}

impl Itso {
    pub fn new(memory: &Memory<'_>) -> Option<Self> {
        let bytes = file(memory, APPLICATION, FILE)?.first_chunk::<SIZE>()?;
        // The number starts with the third byte. Momentum writes the 16 bytes as two numbers and counts letters, so it
        // misses a card whose first byte is below 16, and puts wrong digits together when the ninth is.
        let number = Number::of_decimal(&bytes[2..11], &[6, 4, 4, 4])?;
        if !number.digits().starts_with(&[6, 3, 3, 5, 9, 7]) {
            return None;
        }
        Some(Self { number, expires: Date::start_of(1997).plus(bits(bytes, 14 * 8, 16) as i32) })
    }
}
