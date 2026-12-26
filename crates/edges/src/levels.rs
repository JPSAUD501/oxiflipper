// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{Entry, PER_MICRO, Plan, plan::Steps};

/// Pulses for a pin that no timer reaches, as the data of a module on the header: DMA writes the level to the port itself,
/// where a word sets some pins, clears others and leaves the rest alone.
///
/// An entry is one level. The time is where the timer goes around, which is when the next one comes.
#[derive(Debug)]
pub struct Levels {
    steps: Steps,
    low: u32,
    high: u32,
    /// What came so far of the level that the next pulses may still make longer.
    open: (Level, u64),
    whole: (Level, u64),
}

/// What a timer of 32 bits counts without a doubt about which turn it is in.
const LONGEST: u64 = 0x8000_0000;

impl Levels {
    /// With the words for the port, and in microseconds.
    pub const fn new(low: u32, high: u32) -> Self {
        let none = (Level::Low, 0);
        Self { steps: Steps::new(PER_MICRO), low, high, open: none, whole: none }
    }

    fn entry(&self, level: Level, length: u64) -> Entry {
        let pin = match level {
            Level::Low => self.low,
            Level::High => self.high,
        };
        // One that goes around after a single tick stands still.
        Entry { time: length.max(2) as u32 - 1, pin }
    }
}

impl Plan for Levels {
    fn ahead(&self) -> u32 {
        0
    }

    fn step(&self) -> u32 {
        self.steps.step()
    }

    fn feed(&mut self, pulse: Pulse) {
        let ticks = self.steps.of(pulse.length());
        if ticks > 0 && pulse.level() != self.open.0 {
            self.end();
            self.open.0 = pulse.level();
        }
        self.open.1 += ticks;
    }

    fn end(&mut self) {
        self.whole = core::mem::replace(&mut self.open, (Level::Low, 0));
    }

    fn next(&mut self) -> Option<Entry> {
        let (level, left) = self.whole;
        let length = left.min(LONGEST);
        self.whole.1 -= length;
        (length > 0).then(|| self.entry(level, length))
    }

    fn rest(&self) -> Entry {
        self.entry(Level::Low, LONGEST)
    }
}
