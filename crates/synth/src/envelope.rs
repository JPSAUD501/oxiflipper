// SPDX-License-Identifier: GPL-3.0-only

use crate::FULL;

const TOP: u32 = 0xff << 17;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// No key was pressed yet, it stays as loud as it is, or it is over.
    Rest,
    Attack,
    Decay,
    Release,
}

/// How loud a voice is, from the key that goes down to the silence after it came up. The times go from 0, which is at
/// once, to 255, which is 47 seconds.
#[derive(Clone, Debug)]
pub struct Envelope {
    attack: u8,
    decay: u8,
    /// How loud it stays, up to 255. At 0 it goes to the end by itself.
    pub sustain: u8,
    release: u8,
    pub volume: u8,
    stage: Stage,
    is_open: bool,
    level: u32,
    speed: u32,
}

/// How much the level changes in one sample.
fn speed(time: u8) -> u32 {
    let time = u32::from(time);
    // Momentum's engine counts for 22,050 samples in a second and plays twice as many.
    TOP / (time * time * 32).max(1) / 2
}

impl Envelope {
    pub(crate) const NEW: Self = Self {
        attack: 0,
        decay: 0,
        sustain: 0,
        release: 0,
        volume: 0,
        stage: Stage::Rest,
        is_open: false,
        level: 0,
        speed: 0,
    };

    /// Whether the sound that a key began is not over.
    pub const fn is_open(&self) -> bool {
        self.is_open
    }

    /// A time that changes for the stage that is there is heard at once.
    pub fn set_attack(&mut self, time: u8) {
        self.attack = time;
        self.change_speed(Stage::Attack, time);
    }

    pub fn set_decay(&mut self, time: u8) {
        self.decay = time;
        self.change_speed(Stage::Decay, time);
    }

    pub fn set_release(&mut self, time: u8) {
        self.release = time;
        self.change_speed(Stage::Release, time);
    }

    fn change_speed(&mut self, stage: Stage, time: u8) {
        if self.stage == stage {
            self.speed = speed(time);
        }
    }

    /// The key goes down.
    pub fn press(&mut self) {
        (self.level, self.speed, self.stage, self.is_open) = (0, speed(self.attack), Stage::Attack, true);
    }

    /// The key comes up.
    pub fn lift(&mut self) {
        (self.speed, self.stage) = (speed(self.release), Stage::Release);
    }

    pub(crate) fn next(&mut self, input: i32) -> i32 {
        match self.stage {
            Stage::Attack => {
                self.level += self.speed;
                if self.level >= TOP {
                    (self.level, self.speed, self.stage) = (TOP, speed(self.decay), Stage::Decay);
                }
            }
            Stage::Decay => {
                let rest = u32::from(self.sustain) << 17;
                if self.level > rest + self.speed {
                    self.level -= self.speed;
                } else {
                    self.stage = if self.sustain == 0 { Stage::Release } else { Stage::Rest };
                    (self.level, self.speed) = (rest, speed(self.release));
                }
            }
            Stage::Release if self.level > self.speed => self.level -= self.speed,
            Stage::Release => (self.level, self.stage, self.is_open) = (0, Stage::Rest, false),
            Stage::Rest => {}
        }
        input * (self.level >> 10) as i32 / (TOP >> 10) as i32 * i32::from(self.volume) / i32::from(FULL)
    }
}
