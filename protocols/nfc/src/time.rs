// SPDX-License-Identifier: GPL-3.0-only

/// A length of time in cycles of the reader's field, of which there are 13.56 million a second. It holds 316 seconds.
///
/// Every time of the standards is a number of these, and so is the clock of the chip.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]
pub struct Cycles(pub u32);

impl Cycles {
    pub const fn micros(micros: u32) -> Self {
        Self((micros as u64 * 1356 / 100) as u32)
    }

    pub const fn millis(millis: u32) -> Self {
        Self((millis as u64 * 13_560) as u32)
    }

    pub const fn plus(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}
