// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{Entry, PER_MICRO, Plan, plan::Steps};

/// What a timer counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tick {
    Microsecond,
    /// A wave of the field of a reader, which should be 8 us. The signal keeps step with the reader that way.
    FieldWave,
}

/// How many bits a timer has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Width {
    Sixteen,
    ThirtyTwo,
}

/// Pulses as levels of a pin: the data of the Sub-GHz chip, the coil of RFID and the contact of the iButton.
///
/// An entry is one turn of the timer: at rest first, and then not. The time is where the timer goes around, and the pin
/// is where it compares, which is when the level changes. In this order nothing moves while DMA writes the two, right
/// after a turn began: the pin is at rest by the old values and by the new ones. The price is one tick of rest in front
/// of a signal that does not begin with any, and in a level that is longer than the timer can count.
#[derive(Debug)]
pub struct Waves {
    steps: Steps,
    level_at_rest: Level,
    longest: u64,
    never: u32,
    /// What came so far of the turn that the next pulses may still make longer.
    open: Turn,
    whole: Turn,
}

/// In ticks.
#[derive(Clone, Copy, Debug)]
struct Turn {
    rest: u64,
    other: u64,
}

impl Turn {
    const NONE: Self = Self { rest: 0, other: 0 };
}

impl Waves {
    pub const fn new(tick: Tick, width: Width, level_at_rest: Level) -> Self {
        let step = match tick {
            Tick::Microsecond => PER_MICRO,
            Tick::FieldWave => 8 * PER_MICRO,
        };
        let (longest, never) = match width {
            Width::Sixteen => (0xffff, 0xffff),
            Width::ThirtyTwo => (0x7fff_ffff, 0xffff_ffff),
        };
        Self { steps: Steps::new(step), level_at_rest, longest, never, open: Turn::NONE, whole: Turn::NONE }
    }

    fn entry(length: u64, pin: u32) -> Entry {
        // One that goes around after a single tick stands still.
        Entry { time: length.max(2) as u32 - 1, pin }
    }
}

/// The low and the high part of an entry of [`Waves`] that count microseconds on a pin that is low at rest, for whoever
/// wants to hear what went out.
pub fn low_and_high(entry: Entry) -> [Pulse; 2] {
    let length = entry.time.saturating_add(1);
    let low = entry.pin.min(length);
    [Pulse::low(low), Pulse::high(length - low)]
}

impl Plan for Waves {
    fn ahead(&self) -> u32 {
        0
    }

    fn step(&self) -> u32 {
        self.steps.step()
    }

    fn feed(&mut self, pulse: Pulse) {
        let ticks = self.steps.of(pulse.length());
        if pulse.level() != self.level_at_rest {
            self.open.other += ticks;
        } else if ticks > 0 {
            if self.open.other > 0 {
                self.end();
            }
            self.open.rest += ticks;
        }
    }

    fn end(&mut self) {
        self.whole = self.open;
        self.open = Turn::NONE;
    }

    fn next(&mut self) -> Option<Entry> {
        let Turn { rest, other } = self.whole;
        if rest > self.longest || (rest > 0 && other == 0) {
            let length = rest.min(self.longest);
            self.whole.rest -= length;
            return Some(Self::entry(length, self.never));
        }
        if other == 0 {
            return None;
        }
        let rest = rest.max(1);
        let length = (rest + other).min(self.longest);
        self.whole = Turn { rest: 0, other: rest + other - length };
        Some(Self::entry(length, rest as u32))
    }

    fn rest(&self) -> Entry {
        Self::entry(self.longest, self.never)
    }
}
