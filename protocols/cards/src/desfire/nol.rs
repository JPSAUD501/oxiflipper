// SPDX-License-Identifier: GPL-3.0-only

//! nol, of Dubai. It only gives its number, as Metroflip's `nol.c` by Torron reads it.

use oxiflipper_desfire::Memory;

use super::{Id, file};
use crate::Number;
use crate::bits::bits;

/// What says that a card is a nol.
pub const SYSTEM: Id = [0x00, 0x40, 0x78];
/// Where the number is.
pub const APPLICATION: Id = [0xFF, 0xFF, 0xFF];
pub const FILE: u8 = 0x08;

const SIZE: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nol {
    pub number: Number,
}

impl Nol {
    pub fn new(memory: &Memory<'_>) -> Option<Self> {
        memory.application(SYSTEM)?;
        let bytes = file(memory, APPLICATION, FILE)?.first_chunk::<SIZE>()?;
        Some(Self { number: Number::new(bits(bytes, 61, 32), &[3, 3, 4]) })
    }
}
