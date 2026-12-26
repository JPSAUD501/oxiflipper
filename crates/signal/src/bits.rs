// SPDX-License-Identifier: GPL-3.0-only

//! Fields that do not start or end where a byte does. The first bit is the highest one of the first byte.
//!
//! They are read and written in a hundred places, and a copy of the loop in each of them takes more flash than all else
//! that is done there. So these are never inlined.

use crate::{Joined, Level, Pulse};

/// Up to 64 bits from a place on, as a number. Bits past the end are zero.
#[inline(never)]
pub fn read(bytes: &[u8], from: usize, count: u32) -> u64 {
    pieces(from, count).fold(0, |number, piece| {
        let byte = bytes.get(piece.index).copied().unwrap_or(0);
        number << piece.count | u64::from(byte >> piece.below & piece.mask())
    })
}

/// Puts the lowest bits of a number from a place on, the highest of them first. Bits past the end are lost.
#[inline(never)]
pub fn write(bytes: &mut [u8], from: usize, count: u32, number: u64) {
    for piece in pieces(from, count) {
        if let Some(byte) = bytes.get_mut(piece.index) {
            let part = number.checked_shr(piece.rest).unwrap_or(0) as u8 & piece.mask();
            *byte = *byte & !(piece.mask() << piece.below) | part << piece.below;
        }
    }
}

/// So many bits from a place on, where each lasts so many microseconds and a 1 is high. Upstream has a flag for bits that
/// end where a byte does. Those start as many bits further on as the first byte has too many.
pub fn pulses(bytes: &[u8], from: usize, count: usize, length: u32) -> impl Iterator<Item = Pulse> {
    let pulse = move |at| Pulse::new(Level::from(read(bytes, at, 1) == 1), length);
    Joined::new((from..from.saturating_add(count)).map(pulse))
}

/// The bits of a field that are in the same byte.
struct Piece {
    index: usize,
    count: u32,
    /// How many bits of the byte come after them.
    below: u32,
    /// How many bits of the field come after them.
    rest: u32,
}

impl Piece {
    fn mask(&self) -> u8 {
        u8::MAX >> (8 - self.count)
    }
}

fn pieces(from: usize, count: u32) -> impl Iterator<Item = Piece> {
    let (mut index, mut start, mut rest) = (from / 8, from as u32 % 8, count);
    core::iter::from_fn(move || {
        if rest == 0 {
            return None;
        }
        let count = rest.min(8 - start);
        rest -= count;
        let piece = Piece { index, count, below: 8 - start - count, rest };
        (index, start) = (index + 1, 0);
        Some(piece)
    })
}

/// The lowest bits of a number in the opposite order, for a code that sends the other end first.
pub const fn reversed(number: u64, count: u32) -> u64 {
    match count {
        0 => 0,
        1..64 => number.reverse_bits() >> (64 - count),
        _ => number.reverse_bits(),
    }
}
