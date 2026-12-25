// SPDX-License-Identifier: GPL-3.0-only

//! myki, of Melbourne. It only gives its number, as Momentum's `myki.c` reads it.

use oxiflipper_desfire::Memory;

use super::{Id, file};
use crate::Number;

pub const APPLICATION: Id = [0x00, 0x11, 0xF2];
pub const FILE: u8 = 0x0F;

/// The first six digits of every myki, from the standard for the numbers of cards.
const ISSUER: u32 = 308_425;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Myki {
    /// With its last digit, which checks the others and is not on the chip.
    pub number: Number,
}

impl Myki {
    pub fn new(memory: &Memory<'_>) -> Option<Self> {
        let (issuer, rest) = file(memory, APPLICATION, FILE)?.split_first_chunk()?;
        let own = u32::from_le_bytes(*rest.first_chunk()?);
        if u32::from_le_bytes(*issuer) != ISSUER || !(10_000_000..100_000_000).contains(&own) {
            return None;
        }
        let number = u64::from(ISSUER) * 100_000_000 + u64::from(own);
        Some(Self { number: Number::new(number * 10 + check_digit(number), &[1, 5, 4, 4, 1]) })
    }
}

/// The digit of Luhn: from the right, every other digit counts twice.
fn check_digit(mut number: u64) -> u64 {
    let mut sum = 0;
    let mut is_doubled = true;
    while number > 0 {
        let digit = number % 10 * if is_doubled { 2 } else { 1 };
        sum += digit / 10 + digit % 10;
        number /= 10;
        is_doubled = !is_doubled;
    }
    (10 - sum % 10) % 10
}
