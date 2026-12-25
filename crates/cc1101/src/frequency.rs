// SPDX-License-Identifier: GPL-3.0-only

const CRYSTAL: u64 = 26_000_000;

/// Where the chip can be tuned. There is no other frequency, so a number is checked once, where it comes in.
///
/// The three ranges are upstream's, and wider than what the data sheet promises: 300 to 348, 387 to 464 and 779 to 928
/// MHz. Near the ends the synthesizer may not lock, and then tuning says so.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Frequency(u32);

impl Frequency {
    pub const fn new(hertz: u32) -> Option<Self> {
        match hertz {
            281_000_000..=361_000_000 | 378_000_000..=481_000_000 | 749_000_000..=962_000_000 => Some(Self(hertz)),
            _ => None,
        }
    }

    pub const fn hertz(self) -> u32 {
        self.0
    }

    /// What the chip is really tuned to: it moves in steps of 397 Hz.
    pub const fn real(self) -> u32 {
        ((self.word() as u64 * CRYSTAL) >> 16) as u32
    }

    /// In hertz, so many steps of the chip from here.
    pub(crate) const fn moved(self, steps: i32) -> u32 {
        self.0.saturating_add_signed(((steps as i64 * CRYSTAL as i64) >> 16) as i32)
    }

    pub const fn path(self) -> Path {
        match self.0 {
            0..=361_000_000 => Path::Low,
            361_000_001..=481_000_000 => Path::Middle,
            _ => Path::High,
        }
    }

    /// In the steps of the chip.
    pub(crate) const fn word(self) -> u32 {
        (((self.0 as u64) << 16) / CRYSTAL) as u32
    }
}

/// How the chip inside reaches the antenna. Each has its own filter, and only one is joined at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Path {
    /// None of them.
    Isolated,
    /// Around 315 MHz.
    Low,
    /// Around 433 MHz.
    Middle,
    /// Around 868 and 915 MHz.
    High,
}
