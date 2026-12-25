// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{Beat, Entry, Plan, plan::Steps};

/// Pulses that switch a carrier on and off, counted in whole waves of it: infrared, and the field of RFID when it writes.
///
/// The time of an entry is for the repetition counter: the number of waves, less one. The timer loads that one entry
/// ahead of the pin, which is the mode of the channel.
#[derive(Debug)]
pub struct Bursts {
    steps: Steps,
    level_at_rest: Level,
    level: Level,
    waves: u64,
}

/// In waves.
const LONGEST: u64 = 1 << 16;

impl Bursts {
    pub const fn new(beat: Beat, level_at_rest: Level) -> Self {
        Self { steps: Steps::new(beat.period as u32), level_at_rest, level: level_at_rest, waves: 0 }
    }

    /// The mode of the first channel in `CCMR1` and of the third in `CCMR2`, which are in the same place.
    pub const fn mode(level: Level) -> u32 {
        const KEEP_COMPARE_UNTIL_NEXT_WAVE: u32 = 1 << 3;
        let mode = match level {
            // Forced off.
            Level::Low => 0b100,
            // PWM mode 2, which is off first.
            Level::High => 0b111,
        };
        mode << 4 | KEEP_COMPARE_UNTIL_NEXT_WAVE
    }
}

impl Plan for Bursts {
    fn ahead(&self) -> u32 {
        1
    }

    fn feed(&mut self, pulse: Pulse) {
        self.level = pulse.level();
        self.waves = self.steps.of(pulse.length());
    }

    fn end(&mut self) {}

    fn next(&mut self) -> Option<Entry> {
        let waves = self.waves.min(LONGEST);
        self.waves -= waves;
        let time = (waves as u32).checked_sub(1)?;
        Some(Entry { time, pin: Self::mode(self.level) })
    }

    fn rest(&self) -> Entry {
        Entry { time: LONGEST as u32 - 1, pin: Self::mode(self.level_at_rest) }
    }
}
