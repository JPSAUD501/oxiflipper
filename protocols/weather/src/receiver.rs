// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Decoder, Level, Pulse};
use oxiflipper_subghz::SILENCE;

use crate::halves::{Ambient, Oregon, OregonV1, Version};
use crate::pairs::{Frame, Hearing, Pair};
use crate::shapes::{COUNT, LISTENERS, Listener};
use crate::{Reading, Sensor};

/// Hears all weather sensors at once. A sensor repeats what it says, and every repetition is found again.
#[derive(Clone, Debug)]
pub struct Receiver {
    level: Option<Level>,
    /// How long the last high pulse was, which only counts with the low one after it.
    high: u16,
    hearings: [Hearing; COUNT],
    oregon2: Oregon,
    oregon3: Oregon,
    oregon_v1: OregonV1,
    ambient: Ambient,
}

impl Receiver {
    pub const fn new() -> Self {
        Self {
            level: None,
            high: 0,
            hearings: [Hearing::Waiting(0); COUNT],
            oregon2: Oregon::new(Version::Two),
            oregon3: Oregon::new(Version::Three),
            oregon_v1: OregonV1::START,
            ambient: Ambient::START,
        }
    }

    fn hear_pair(&mut self, pair: Pair) -> Option<Reading> {
        let mut found = None;
        for (listener, hearing) in LISTENERS.iter().zip(&mut self.hearings) {
            if let Some(frame) = hearing.hear(&listener.shape, pair) {
                found = found.or_else(|| listener.reading(frame));
            }
        }
        found
    }
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder for Receiver {
    type Found = Reading;

    /// When one pulse ends the messages of more than one kind, one of them counts, and all listeners start again.
    fn feed(&mut self, pulse: Pulse) -> Option<Reading> {
        let level = pulse.level();
        if self.level == Some(level) {
            self.reset();
        }
        self.level = Some(level);
        let length = u16::try_from(pulse.length()).unwrap_or(u16::MAX);
        let pair = match level {
            Level::High => {
                self.high = length;
                None
            }
            Level::Low => Some(Pair { high: core::mem::take(&mut self.high), low: length }),
        };
        let found = pair.and_then(|pair| self.hear_pair(pair));
        let others = [
            self.oregon2.hear(level, length),
            self.oregon3.hear(level, length),
            self.ambient.hear(level, length),
            self.oregon_v1.hear(level, length),
        ];
        let found = found.or(others.into_iter().flatten().next())?;
        self.reset();
        self.level = Some(level);
        match pair {
            // What ends a message can start the next one.
            Some(pair) => _ = self.hear_pair(pair),
            None => self.high = length,
        }
        Some(found)
    }

    fn silence(&mut self) -> Option<Reading> {
        match self.level {
            Some(Level::High) => self.feed(Pulse::low(SILENCE)),
            _ => None,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

impl Listener {
    fn reading(&self, frame: Frame) -> Option<Reading> {
        let count = (frame.count + self.hidden).checked_sub(self.tail)?;
        // Many of the checks are happy with nothing but zeros, which no sensor says.
        if !self.sensor.bits().contains(&count) || frame.bits == 0 {
            return None;
        }
        let mut reading = Reading::of(self.sensor, count, (self.check)(frame)?, None);
        if self.sensor == Sensor::EmosE601x {
            reading.id = (frame.bits >> 88) as u32 & 0xFF;
        }
        Some(reading)
    }
}
