// SPDX-License-Identifier: GPL-3.0-only

//! The field of a reader, whose waves the timer counts.

use core::ops::RangeInclusive;

use crate::CLOCK;

/// In hertz. Upstream takes no other for a reader.
pub const READER: RangeInclusive<u32> = 80_000..=200_000;

/// In hertz, from the waves that there were in this many beats of the clock.
pub fn frequency(waves: u32, beats: u32) -> u32 {
    let waves = u64::from(waves) * u64::from(CLOCK);
    waves.checked_div(beats.into()).map_or(0, |hertz| hertz.try_into().unwrap_or(u32::MAX))
}
