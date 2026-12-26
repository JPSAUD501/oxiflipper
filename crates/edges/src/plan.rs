// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use crate::PER_MICRO;

/// What the two channels of DMA write when the timer goes around. One is about time, and the other about the pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub time: u32,
    pub pin: u32,
}

/// Makes entries of pulses. A pulse can make some, or none yet.
pub trait Plan {
    /// By how many entries the timer takes the time of one before its pin.
    fn ahead(&self) -> u32;

    /// How many beats of the clock one step of the time of an entry is.
    fn step(&self) -> u32;

    /// Takes one pulse more. Two of the same level in a row are one longer pulse. Whatever the last one made has to be
    /// taken out first.
    fn feed(&mut self, pulse: Pulse);

    /// There are no more pulses.
    fn end(&mut self);

    /// The next entry that is known.
    fn next(&mut self) -> Option<Entry>;

    /// The pin at rest, for as long as the timer can count.
    fn rest(&self) -> Entry;
}

/// Makes microseconds into steps of some other length, and keeps what does not fit for the next ones. So a signal of a
/// thousand pulses is off by less than one step at its end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Steps {
    /// In beats of the clock.
    step: u32,
    left: i64,
}

impl Steps {
    pub const fn new(step: u32) -> Self {
        Self { step, left: 0 }
    }

    pub const fn step(&self) -> u32 {
        self.step
    }

    pub fn of(&mut self, micros: u32) -> u64 {
        let step = i64::from(self.step);
        let beats = i64::from(micros) * i64::from(PER_MICRO) + self.left;
        let steps = (beats + step / 2).div_euclid(step).max(0);
        self.left = beats - steps * step;
        steps as u64
    }
}
