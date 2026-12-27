// SPDX-License-Identifier: GPL-3.0-only

//! What the light, the vibration and the speaker say. The rhythm carries the meaning and the color repeats it, so it
//! works without seeing color, and without looking. The screen always says it too.

/// What happened. A screen or a mod gives one of these, never a color or a tone.
use oxiflipper_stays::Stays;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Signal {
    Done,
    /// The same without a sound, for a person who chose that for one kind of news.
    DoneQuietly,
    /// The same with the light alone.
    DoneInLight,
    Failed,
    /// The device reads, listens or counts, and nothing outside notices. It lasts for as long as the work does.
    Working,
    /// The same, while something that it needs has not come yet: it records signals, and there is no place by GPS.
    Waiting,
    /// The device acts on something else: it sends, answers a reader, or types on a computer. It lasts for as long as
    /// that does. Only the person starts it, so it does not go on by itself after something came over it.
    Sending,
    /// Something wants the person back. It lasts until a key is pressed.
    Attention,
    /// A time that the person set has come. It lasts until a key is pressed, and it is the one that insists.
    Alarm,
    /// Bytes went out, came in, or came in broken, on a line between two other things. Each is a blink, for each time
    /// that something passes, so nobody has to look at the screen to know that the wires are right.
    ByteOut,
    ByteIn,
    ByteBroken,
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

/// Milliseconds on and off, by turns. The light keeps a color for 100 ms, so no part that is on is shorter.
pub type Rhythm = &'static [u16];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Once(Rhythm),
    /// Again and again, until what it says is over.
    Repeating(Rhythm),
    /// On, until what it says is over.
    Steady,
}

/// The light says what goes on. Vibration and tones come once, when it starts, unless the pattern insists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pattern {
    pub color: Color,
    pub light: Light,
    pub vibration: Rhythm,
    /// Each tone in hertz, and how long it lasts.
    pub tones: &'static [(u16, u16)],
    /// The person asked to be called, so it is there in silence and at full volume too. The vibration and the tones come
    /// again with each round of the light, and the light of the display goes on and off with it.
    pub insists: bool,
}

impl Signal {
    pub const ALL: [Self; 12] = [
        Self::Done,
        Self::DoneQuietly,
        Self::DoneInLight,
        Self::Failed,
        Self::Working,
        Self::Waiting,
        Self::Sending,
        Self::Attention,
        Self::Alarm,
        Self::ByteOut,
        Self::ByteIn,
        Self::ByteBroken,
    ];

    pub const fn pattern(self) -> Pattern {
        const LOW: u16 = 988;
        const HIGH: u16 = 1319;
        /// Two octaves apart, so that who does not hear the one hears the other.
        const BELL: &[(u16, u16)] = &[(2093, 250), (262, 250)];
        const BLINK: Rhythm = &[100, 60];
        let (color, light, vibration, tones): (_, _, Rhythm, &[_]) = match self {
            Self::Done => (Color::Green, Light::Once(&[600]), &[80], &[(LOW, 70), (HIGH, 110)]),
            Self::DoneQuietly => (Color::Green, Light::Once(&[600]), &[80], &[]),
            Self::DoneInLight => (Color::Green, Light::Once(&[600]), &[], &[]),
            Self::Failed => (Color::Red, Light::Once(&[200, 150, 200]), &[80, 100, 80], &[(HIGH, 70), (LOW, 110)]),
            Self::Working => (Color::Blue, Light::Repeating(&[300, 1200]), &[], &[]),
            Self::Waiting => (Color::Blue, Light::Repeating(&[100, 200, 100, 1100]), &[], &[]),
            Self::Sending => (Color::Purple, Light::Steady, &[30], &[]),
            Self::Attention => (Color::Amber, Light::Repeating(&[600, 150, 150, 2000]), &[280], &[(HIGH, 150)]),
            Self::Alarm => (Color::Amber, Light::Repeating(&[250, 250, 250, 1250]), &[250, 250, 250], BELL),
            Self::ByteOut => (Color::Blue, Light::Once(BLINK), &[], &[]),
            Self::ByteIn => (Color::Green, Light::Once(BLINK), &[], &[]),
            Self::ByteBroken => (Color::Red, Light::Once(BLINK), &[], &[]),
        };
        Pattern { color, light, vibration, tones, insists: matches!(self, Self::Alarm) }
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
