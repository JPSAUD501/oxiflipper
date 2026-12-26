// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

/// How many pulses [`App::pulses`](crate::App::pulses) is asked for at once, at most.
pub const MADE: usize = 32;

/// When an app is asked for more of a signal that it makes while it goes out, and for how much. It is for whoever sends
/// it, on a device or on a computer, so that the app is asked in the same way everywhere.
///
/// Radio pulses take 300 microseconds or so, so to ask for each of them alone would leave the app no time for anything
/// else. And what is made long before it goes out does not know of the key that the person just pressed. So the app is
/// asked when less than [`Making::ENOUGH`] is left, and then for about [`Making::PIECE`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Making {
    /// The longest pulse in the last piece.
    longest: u32,
}

impl Making {
    /// In microseconds. An app that takes longer than that to answer is late, and its signal ends.
    pub const ENOUGH: u32 = 40_000;
    pub const PIECE: u32 = 8_000;

    pub const fn new() -> Self {
        // Nothing is known of the first ones, so they are few.
        Self { longest: Self::PIECE / 4 }
    }

    /// How many pulses to ask for, when what the app gave goes on for so many microseconds. None is that this is enough for
    /// now.
    pub fn room(&self, left: u32) -> Option<usize> {
        let count = Self::PIECE.checked_div(self.longest).map_or(MADE, |count| count as usize);
        (left < Self::ENOUGH).then_some(count.clamp(1, MADE))
    }

    /// What the app gave.
    pub fn gave(&mut self, pulses: &[Pulse]) {
        self.longest = pulses.iter().map(|pulse| pulse.length()).max().unwrap_or(0);
    }
}
