// SPDX-License-Identifier: GPL-3.0-only

//! What the speaker plays. It knows one tone at a time, so a sound is made of tones, slides and rests that get softer.
//! All that the device says is one family: see docs/design/interface.md.

/// One part of a sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tone {
    /// Where it begins, in hertz. 0 is silence.
    pub hertz: u16,
    /// Where it ends. It slides there.
    pub to: u16,
    /// In milliseconds.
    pub time: u16,
    /// How loud it begins, in percent of what the person likes. Each step sounds as large as the others.
    pub loud: u8,
    /// How much of that is left at its end, in percent.
    pub left: u8,
}

/// The two notes of the family, a fourth apart: B, from where the dolphin leaps, and E, where it is at home.
pub const LOW: u16 = 988;
pub const HOME: u16 = 1319;

/// What is heard at a moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Heard {
    pub hertz: u16,
    /// In thousandths of what the person likes.
    pub loud: u16,
}

impl Tone {
    /// How often a tone that slides or fades takes a step, in milliseconds. The ear hears no steps in that.
    pub const STEP: u32 = 8;

    pub const fn new(hertz: u16, time: u16) -> Self {
        Self { hertz, to: hertz, time, loud: 100, left: 100 }
    }

    pub const fn rest(time: u16) -> Self {
        Self::new(0, time)
    }

    pub const fn slides(self, to: u16) -> Self {
        Self { to, ..self }
    }

    pub const fn loud(self, loud: u8) -> Self {
        Self { loud, ..self }
    }

    pub const fn fades(self, left: u8) -> Self {
        Self { left, ..self }
    }

    /// Whether it is the same from its beginning to its end.
    pub const fn is_even(&self) -> bool {
        self.hertz == self.to && self.left == 100
    }

    /// This many milliseconds after it began.
    pub fn at(&self, age: u32) -> Heard {
        let time = u32::from(self.time).max(1);
        let age = age.min(time);
        let between = |from: u32, to: u32| (from * (time - age) + to * age) / time;
        let hertz = between(self.hertz.into(), self.to.into()) as u16;
        Heard { hertz, loud: (between(1000, u32::from(self.left) * 10) * u32::from(self.loud) / 100) as u16 }
    }
}
