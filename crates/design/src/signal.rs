// SPDX-License-Identifier: GPL-3.0-only

//! What the light, the vibration and the speaker say. The rhythm carries the meaning and the color repeats it, so it
//! works without seeing color, and without looking. The screen always says it too. What the device says beside these is
//! a [`Cue`](crate::Cue).

use oxiflipper_stays::Stays;

use crate::tone::{HOME, LOW, Tone};

/// What happened. A screen or a mod gives one of these, never a color or a tone.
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

/// How long the motor pushes for what a key does: it is felt, and not noticed. Assumed, as the two below.
pub const TICK: u16 = 16;
/// For something that happened.
pub const SHORT: u16 = 60;
/// For something that wants the person.
pub const LONG: u16 = 280;

/// A light begins at once and goes out softly, unless there is no time for that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Once(Rhythm),
    /// Again and again, until what it says is over.
    Repeating(Rhythm),
    /// The same, and it comes up softly as well.
    Breathes(Rhythm),
    /// On, until what it says is over.
    Steady,
}

/// A part of how a light goes: to this brightness, from 0 to [`FULL`], in so many milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stroke {
    pub to: u8,
    pub time: u16,
}

pub const FULL: u8 = u8::MAX;

/// The light says what goes on. Vibration and tones come once, when it starts, unless the pattern insists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pattern {
    pub color: Color,
    pub light: Light,
    pub vibration: Rhythm,
    pub tones: &'static [Tone],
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

    #[inline(never)]
    pub const fn pattern(self) -> Pattern {
        const DONE: &[Tone] = &[Tone::new(LOW, 70), Tone::new(HOME, 160).fades(20)];
        const FAILED: &[Tone] = &[Tone::new(HOME, 70), Tone::new(LOW, 150).fades(20)];
        const CALLS: &[Tone] = &[Tone::new(HOME, 90), Tone::rest(40), Tone::new(HOME, 220).fades(20)];
        /// Three octaves apart, so that who does not hear the one hears the other.
        const BELL: &[Tone] = &[Tone::new(2093, 250), Tone::new(262, 250)];
        const BLINK: Rhythm = &[100, 60];
        let (color, light, vibration, tones): (_, _, Rhythm, &[_]) = match self {
            Self::Done => (Color::Green, Light::Once(&[600]), &[SHORT], DONE),
            Self::DoneQuietly => (Color::Green, Light::Once(&[600]), &[SHORT], &[]),
            Self::DoneInLight => (Color::Green, Light::Once(&[600]), &[], &[]),
            Self::Failed => (Color::Red, Light::Once(&[200, 150, 450]), &[SHORT, 100, SHORT], FAILED),
            Self::Working => (Color::Blue, Light::Breathes(&[1400, 1000]), &[], &[]),
            Self::Waiting => (Color::Blue, Light::Breathes(&[400, 100, 400, 1500]), &[], &[]),
            Self::Sending => (Color::Purple, Light::Steady, &[TICK], &[]),
            Self::Attention => (Color::Amber, Light::Repeating(&[600, 200, 150, 2000]), &[LONG], CALLS),
            Self::Alarm => (Color::Amber, Light::Repeating(&[250, 250, 250, 1250]), &[250, 250, 250], BELL),
            Self::ByteOut => (Color::Blue, Light::Once(BLINK), &[], &[]),
            Self::ByteIn => (Color::Green, Light::Once(BLINK), &[], &[]),
            Self::ByteBroken => (Color::Red, Light::Once(BLINK), &[], &[]),
        };
        Pattern { color, light, vibration, tones, insists: matches!(self, Self::Alarm) }
    }
}

impl Light {
    /// While the battery fills. It lasts for hours, and somebody may sleep beside it.
    pub const CHARGING: Self = Self::Breathes(&[3600, 400]);

    /// Whether it goes on until it is ended. What does not last ends by itself.
    pub const fn lasts(&self) -> bool {
        !matches!(self, Self::Once(_))
    }

    /// The same, and then it is over.
    pub const fn once(self) -> Self {
        Self::Once(self.rhythm())
    }

    const fn rhythm(&self) -> Rhythm {
        match self {
            Self::Steady => &[],
            Self::Once(rhythm) | Self::Repeating(rhythm) | Self::Breathes(rhythm) => rhythm,
        }
    }

    /// How long it takes to say it once, in milliseconds.
    pub fn length(&self) -> u32 {
        const STEADY: u32 = 1000;
        match self {
            Self::Steady => STEADY,
            _ => self.rhythm().iter().map(|part| u32::from(*part)).sum(),
        }
    }

    /// How it goes once, from the dark. All of them take [`Light::length`] and end in the dark, except those of
    /// [`Light::Steady`], which comes up and stays.
    pub fn strokes(&self) -> impl Iterator<Item = Stroke> + use<> {
        const COMES: u16 = 150;
        let stroke = |to, time| Stroke { to, time };
        let steady = matches!(self, Self::Steady).then_some(stroke(FULL, COMES));
        let breathes = matches!(self, Self::Breathes(_));
        let pairs = self.rhythm().chunks(2).flat_map(move |pair| {
            let (on, off) = match pair {
                [on, off, ..] => (*on, *off),
                [on] => (*on, 0),
                [] => (0, 0),
            };
            if breathes {
                let rises = on / 5 * 2;
                [stroke(FULL, rises), stroke(FULL, 0), stroke(0, on - rises), stroke(0, off)]
            } else if off == 0 {
                let fades = fades(on, 60);
                [stroke(FULL, 0), stroke(FULL, on - fades), stroke(0, fades), stroke(0, 0)]
            } else {
                let fades = fades(off, 75);
                [stroke(FULL, 0), stroke(FULL, on), stroke(0, fades), stroke(0, off - fades)]
            }
        });
        steady.into_iter().chain(pairs)
    }

    /// How bright it is this many milliseconds after it began, from 0 to [`FULL`].
    pub fn level(&self, age: u32) -> u8 {
        let comes_again = self.lasts() && *self != Self::Steady;
        let mut left = if comes_again { age % self.length().max(1) } else { age };
        let mut now = 0;
        for Stroke { to, time } in self.strokes() {
            let time = u32::from(time);
            if left < time {
                return ((u32::from(now) * (time - left) + u32::from(to) * left) / time) as u8;
            }
            left -= time;
            now = to;
        }
        now
    }
}

/// How long a light takes to go out in this time, of which it may have so many percent.
fn fades(time: u16, percent: u32) -> u16 {
    /// The part that makes the light cannot take every step in less.
    const LEAST: u16 = 125;
    const LONGEST: u16 = 350;
    let time = (u32::from(time) * percent / 100) as u16;
    if time < LEAST { 0 } else { time.min(LONGEST) }
}

impl Pattern {
    /// Whether it goes on until it is ended. What does not last ends by itself.
    pub const fn lasts(&self) -> bool {
        self.light.lasts()
    }

    /// How long the light takes to say it once, in milliseconds.
    pub fn length(&self) -> u32 {
        self.light.length()
    }

    /// In how many milliseconds [`Pattern::is_lit`] may say something else, this long after the pattern started. One that
    /// is over has nothing left to change.
    pub fn changes_in(&self, age: u32) -> Option<u32> {
        let mut left = if self.lasts() { age.checked_rem(self.length())? } else { age };
        self.light.rhythm().iter().find_map(|part| {
            let rest = u32::from(*part).checked_sub(left).filter(|rest| *rest > 0);
            left = left.saturating_sub((*part).into());
            rest
        })
    }

    /// Whether the rhythm is on, this many milliseconds after the pattern started. The light may still be on its way
    /// there: see [`Light::level`].
    pub fn is_lit(&self, age: u32) -> bool {
        if self.light == Light::Steady {
            return true;
        }
        let mut left = if self.lasts() { age % self.length().max(1) } else { age };
        let part = self.light.rhythm().iter().position(|part| {
            let is_now = left < u32::from(*part);
            left = left.saturating_sub((*part).into());
            is_now
        });
        part.is_some_and(|part| part % 2 == 0)
    }
}
