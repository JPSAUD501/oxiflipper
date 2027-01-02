// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

/// The memory protection has 8 regions for everything. This many cover any piece of memory, so an app takes six: three
/// for its code, and three for its data.
pub const REGIONS: usize = 3;

/// The smallest part of a region that can be left out has 32 bytes, because a region of less than 256 is not divided.
const FINEST: u32 = 32;
const EIGHTHS: u32 = 8;
/// How many parts a piece has at most. Then they are in three regions at most, wherever the first one is.
const PARTS: u32 = 16;

/// What an app may do with a piece of its memory. Nothing is ever both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    /// It runs and reads it.
    Code,
    /// It reads and writes it.
    Data,
}

/// A region of the memory protection, as the chip knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    /// A multiple of its size.
    pub start: u32,
    /// A power of two, from 256 on.
    pub size: u32,
    /// The lowest bit is for its first eighth. An eighth whose bit is set does not belong to the region.
    pub left_out: u8,
    pub access: Access,
}

impl Region {
    pub const NOTHING: Self = Self { start: 0, size: 256, left_out: u8::MAX, access: Access::Data };

    pub fn is_empty(&self) -> bool {
        self.left_out == u8::MAX
    }
}

/// What a piece of memory of this size has to start and to end at a multiple of, for [`cover`]. None when it is larger than
/// any memory.
pub const fn grain(size: u32) -> Option<u32> {
    let mut grain = FINEST;
    while grain * PARTS < size {
        if grain >= 1 << 20 {
            return None;
        }
        grain *= 2;
    }
    Some(grain)
}

/// The regions that cover this piece of memory, and not one byte more. None when it does not start and end where it has to.
pub fn cover(piece: Range<u32>, access: Access, regions: &mut [Region; REGIONS]) -> Option<()> {
    let grain = grain(piece.end.checked_sub(piece.start)?)?;
    if !piece.start.is_multiple_of(grain) || !piece.end.is_multiple_of(grain) {
        return None;
    }
    let size = EIGHTHS * grain;
    let mut start = piece.start - piece.start % size;
    for region in regions {
        let mut left_out = 0;
        for eighth in 0..EIGHTHS {
            left_out |= u8::from(!piece.contains(&(start + eighth * grain))) << eighth;
        }
        *region = Region { start, size, left_out, access };
        start += size;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// The rules of the ARMv7-M manual for a region decide which bytes it has.
        #[test]
        fn a_piece_is_covered_to_the_byte(start in 0_u32..5000, count in 1_u32..=PARTS, power in 5_u32..14) {
            let grain = 1 << power;
            let base = 0x2000_0000 + start / 32 * grain;
            let piece = base..base + count * grain;
            // A small piece may start at a multiple of less.
            let mut regions = [Region::NOTHING; REGIONS];
            cover(piece.clone(), Access::Data, &mut regions).expect("it starts and ends at a multiple");
            for region in &regions {
                prop_assert!(region.size.is_power_of_two() && region.size >= 256);
                prop_assert!(region.start.is_multiple_of(region.size));
            }
            let has = |at: u32| {
                let covers = |region: &Region| {
                    (region.start..region.start + region.size).contains(&at)
                        && region.left_out >> ((at - region.start) / (region.size / 8)) & 1 == 0
                };
                regions.iter().any(covers)
            };
            for at in (piece.start - 3 * grain..piece.end + 3 * grain).step_by(16) {
                prop_assert_eq!(has(at), piece.contains(&at), "{:#x}", at);
            }
        }
    }
}
