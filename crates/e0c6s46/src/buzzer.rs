// SPDX-License-Identifier: GPL-3.0-only

use crate::CLOCK;

/// What the buzzer gives at a moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tone {
    /// From 0, the highest, to 7.
    pitch: u8,
    /// How far the envelope is, from 0, which is as loud as it gets, to 7.
    level: u8,
}

impl Tone {
    /// How many cycles of the clock one wave takes: 4,096 Hz is the highest tone, and 1,170.3 Hz the lowest.
    const fn wave(self) -> u32 {
        [8, 10, 12, 14, 16, 20, 24, 28][self.pitch as usize]
    }

    /// In hundredths of a hertz.
    pub const fn centihertz(self) -> u32 {
        CLOCK * 100 / self.wave()
    }

    /// For how much of a wave the buzzer is on, in thousandths. It is this that the envelope makes less and less: a
    /// narrow wave is weaker than an even one.
    pub const fn duty(self) -> u32 {
        // Table 10.4.1 counts in halves of the cycles of the highest four tones.
        let (parts, most) = [(16, 8), (20, 8), (24, 12), (28, 12)][(self.pitch % 4) as usize];
        (most - self.level as u32) * 1000 / parts
    }
}

/// What the program cannot see of the buzzer.
#[derive(Clone, Copy)]
pub struct Buzzer {
    level: u8,
    /// When the level last changed.
    since: u32,
    /// When a single short tone ends.
    shot: Option<u32>,
}

impl Buzzer {
    pub const fn new() -> Self {
        Self { level: 0, since: 0, shot: None }
    }

    /// The envelope begins again, as loud as it gets.
    pub const fn restart(&mut self, now: u32) {
        (self.level, self.since) = (0, now);
    }

    pub fn shoot(&mut self, now: u32, is_long: bool) {
        self.shot = Some(now.wrapping_add(if is_long { CLOCK / 16 } else { CLOCK / 32 }));
    }

    pub const fn is_shooting(&self) -> bool {
        self.shot.is_some()
    }

    pub fn pass(&mut self, now: u32, is_slow: bool) {
        let period = if is_slow { CLOCK / 8 } else { CLOCK / 16 };
        if self.level < 7 && now.wrapping_sub(self.since) >= period {
            (self.level, self.since) = (self.level + 1, self.since.wrapping_add(period));
        }
        self.shot = self.shot.filter(|end| end.wrapping_sub(now) as i32 > 0);
    }

    pub const fn tone(&self, pitch: u8, has_envelope: bool) -> Tone {
        Tone { pitch: pitch & 7, level: if has_envelope { self.level } else { 0 } }
    }
}
