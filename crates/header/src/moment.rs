// SPDX-License-Identifier: GPL-3.0-only

/// A time that two clocks told at once: one that never goes round, in ticks of 1/32768 s, and the beats of the core, 64 to
/// a microsecond, which go round every 67 seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub ticks: u64,
    pub beats: u32,
}

const TICKS: u128 = 32_768;
const BEATS: u128 = 64_000_000;

impl Moment {
    /// How many microseconds passed since that one.
    pub const fn since(self, earlier: Self) -> u64 {
        self.beats_since(earlier) / 64
    }

    /// The same in beats, which say it exactly. The ticks say how often they went round.
    pub const fn beats_since(self, earlier: Self) -> u64 {
        let about = (self.ticks.saturating_sub(earlier.ticks) as u128 * BEATS / TICKS) as u64;
        let beats = self.beats.wrapping_sub(earlier.beats) as u64;
        // The round that is the nearest to what the ticks say.
        let rounds = (about + (1 << 31)).saturating_sub(beats) >> 32;
        (rounds << 32) + beats
    }

    /// The moment not long before this one when the beats were at that.
    pub const fn back_at(self, beats: u32) -> Self {
        let passed = self.beats.wrapping_sub(beats) as u128 * TICKS / BEATS;
        Self { ticks: self.ticks.saturating_sub(passed as u64), beats }
    }
}
