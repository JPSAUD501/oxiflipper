// SPDX-License-Identifier: GPL-3.0-only

//! The field of a reader, whose waves the timer counts.

use core::ops::RangeInclusive;

use crate::CLOCK;

/// In hertz. Upstream takes no other for a reader.
pub const READER: RangeInclusive<u32> = 80_000..=200_000;

/// In hertz, from the waves that there were in this many beats of the clock.
pub fn frequency(waves: u32, beats: u64) -> u32 {
    let waves = u64::from(waves) * u64::from(CLOCK);
    waves.checked_div(beats).map_or(0, |hertz| hertz.try_into().unwrap_or(u32::MAX))
}

/// Says whether a reader is there while the device is a card for it, by nothing but the count of its waves. The timer that
/// loads the field needs that count anyway, so it takes no other one.
#[derive(Debug)]
pub struct Watch {
    is_there: bool,
    /// The count at the last look, and when that was.
    waves: u32,
    seen: u64,
    frequency: u32,
    /// The last look at which there was one.
    was_there: u64,
}

impl Watch {
    /// In beats: 10 ms, in which a reader makes at least 800 waves.
    const BETWEEN: u64 = CLOCK as u64 / 100;
    /// In beats: 100 ms. A reader that turns its field off for a moment is still there.
    const GONE: u64 = CLOCK as u64 / 10;

    pub const fn new(now: u64) -> Self {
        Self { is_there: false, waves: 0, seen: now, frequency: 0, was_there: 0 }
    }

    /// Takes how many waves there were until `now`. The count may go around and start again, and `now` may not.
    pub fn look(&mut self, waves: u32, now: u64) -> bool {
        let time = now.saturating_sub(self.seen);
        if time >= Self::BETWEEN {
            let frequency = frequency(waves.wrapping_sub(self.waves), time);
            if READER.contains(&frequency) {
                (self.is_there, self.was_there, self.frequency) = (true, now, frequency);
            } else if now - self.was_there >= Self::GONE {
                self.is_there = false;
            }
            (self.waves, self.seen) = (waves, now);
        }
        self.is_there
    }

    /// In hertz, as the last look had it that felt a field. It is true to one wave in the time between two looks, which is
    /// at most 100 Hz.
    pub const fn frequency(&self) -> Option<u32> {
        if self.is_there { Some(self.frequency) } else { None }
    }

    /// When the next look can say something new.
    pub const fn next_look(&self) -> u64 {
        self.seen + Self::BETWEEN
    }
}
