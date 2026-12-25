// SPDX-License-Identifier: GPL-3.0-only

//! What the light, the vibration and the speaker say. The rhythm carries the meaning and the color repeats it, so it
//! works without seeing color, and without looking. The screen always says it too.

/// What happened. A screen or a mod gives one of these, never a color or a tone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    Done,
    Failed,
    /// The device reads, listens or counts, and nothing outside notices. It lasts for as long as the work does.
    Working,
    /// The device acts on something else: it sends, answers a reader, or types on a computer. It lasts for as long as that
    /// does. Only the person starts it, so it does not go on by itself after something came over it.
    Sending,
    /// Something wants the person back. It lasts until a key is pressed.
    Attention,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Green,
    Red,
    Blue,
    Purple,
    Amber,
    White,
}

/// Milliseconds on and off, by turns.
pub type Rhythm = &'static [u16];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Once(Rhythm),
    /// Again and again, until what it says is over.
    Repeating(Rhythm),
    /// On, until what it says is over.
    Steady,
}

/// The light says what goes on. Vibration and tones come once, when it starts, so nothing ever buzzes on its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pattern {
    pub color: Color,
    pub light: Light,
    pub vibration: Rhythm,
    /// Each tone in hertz, and how long it lasts.
    pub tones: &'static [(u16, u16)],
}

impl Signal {
    pub const fn pattern(self) -> Pattern {
        const LOW: u16 = 988;
        const HIGH: u16 = 1319;
        let (color, light, vibration, tones): (_, _, Rhythm, &[_]) = match self {
            Self::Done => (Color::Green, Light::Once(&[600]), &[80], &[(LOW, 70), (HIGH, 110)]),
            Self::Failed => (Color::Red, Light::Once(&[200, 150, 200]), &[80, 100, 80], &[(HIGH, 70), (LOW, 110)]),
            Self::Working => (Color::Blue, Light::Repeating(&[300, 1200]), &[], &[]),
            Self::Sending => (Color::Purple, Light::Steady, &[30], &[]),
            Self::Attention => (Color::Amber, Light::Repeating(&[600, 150, 150, 2000]), &[280], &[(HIGH, 150)]),
        };
        Pattern { color, light, vibration, tones }
    }
}

impl Pattern {
    /// Whether it goes on until it is ended. What does not last ends by itself.
    pub const fn lasts(&self) -> bool {
        !matches!(self.light, Light::Once(_))
    }

    /// How long the light takes to say it once, in milliseconds.
    pub fn length(&self) -> u32 {
        const STEADY: u32 = 1000;
        match self.light {
            Light::Steady => STEADY,
            Light::Once(rhythm) | Light::Repeating(rhythm) => rhythm.iter().map(|part| u32::from(*part)).sum(),
        }
    }

    /// Whether the light is on, this many milliseconds after the pattern started.
    pub fn is_lit(&self, age: u32) -> bool {
        let rhythm = match self.light {
            Light::Steady => return true,
            Light::Once(rhythm) | Light::Repeating(rhythm) => rhythm,
        };
        let mut left = if self.lasts() { age % self.length().max(1) } else { age };
        let part = rhythm.iter().position(|part| {
            let is_now = left < u32::from(*part);
            left = left.saturating_sub((*part).into());
            is_now
        });
        part.is_some_and(|part| part % 2 == 0)
    }
}
