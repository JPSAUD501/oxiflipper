// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Pitch;
use oxiflipper_tones::{RATE, Sine};

use crate::pads::Key;

/// One key as it is heard: two tones at once, and the pulses of a coin.
#[derive(Clone, Copy)]
pub struct Voice {
    tones: [Sine; 2],
    /// Each tone is this part of a sample.
    share: i32,
    pulses: Option<Pulses>,
    at: u32,
}

/// In samples.
#[derive(Clone, Copy)]
struct Pulses {
    time: u32,
    /// From the start of one to the start of the next.
    period: u32,
    whole: u32,
}

impl Voice {
    pub fn new(key: &Key) -> Self {
        let samples = |milliseconds: u32| milliseconds * RATE / 1000;
        let pulses = key.pulses.map(|pulses| {
            let (count, time, gap) = (u32::from(pulses.count), pulses.time.into(), pulses.gap.into());
            let period = samples(time + gap);
            Pulses { time: samples(time), period, whole: count * period - samples(gap) }
        });
        let share = if key.tones[1] == 0 { 1 } else { 2 };
        Self { tones: key.tones.map(|hertz| Sine::new(Pitch::hertz(hertz))), share, pulses, at: 0 }
    }

    /// It goes on to its own end, whatever the finger does.
    pub const fn has_end(&self) -> bool {
        self.pulses.is_some()
    }

    /// None is the end.
    pub fn next(&mut self) -> Option<i16> {
        let is_heard = match self.pulses {
            Some(pulses) if self.at >= pulses.whole => return None,
            Some(pulses) => self.at % pulses.period < pulses.time,
            None => true,
        };
        self.at = self.at.wrapping_add(1);
        let sum = self.tones.iter_mut().map(|tone| i32::from(tone.sample())).sum::<i32>() / self.share;
        Some(if is_heard { sum as i16 } else { 0 })
    }
}
