// SPDX-License-Identifier: GPL-3.0-only

//! What a script says with light, sound and vibration: the module `notification`.
//!
//! The script goes on while its signals are given, one after the other, by its own clock: it stands still with the script.
//! Whoever has the [`Person`] knows what the person switched off, so nothing here asks whether something may be heard.

use core::cell::Cell;

use oxiflipper_design::Signal;
use oxiflipper_ports::{Person, Sign};
use oxiflipper_script::{Choice, Fault, OneOf, Text, Values};

/// What a script can ask for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Success,
    Error,
    Blink,
    Vibrate,
    Tone,
    Light,
}

#[derive(Clone, Copy)]
pub enum Saying {
    Ours(Signal),
    Own(Sign),
}

/// The longest that one of them takes, in milliseconds.
const LONGEST: u32 = 5000;
/// What a person hears of a tone, in hertz.
const HEARD: core::ops::RangeInclusive<u32> = 20..=20_000;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Color([u8; 3]);

impl Choice for Color {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("red", Self([255, 0, 0])),
        ("green", Self([0, 255, 0])),
        ("blue", Self([0, 0, 255])),
        ("yellow", Self([255, 255, 0])),
        ("cyan", Self([0, 255, 255])),
        ("magenta", Self([255, 0, 255])),
    ];
}

impl Saying {
    /// What the script asked for with this call.
    pub fn asked(values: &dyn Values, way: Way) -> Result<Self, Fault> {
        let time = |at| {
            let time: u32 = values.argument(at)?;
            Some(time).filter(|time| *time <= LONGEST).map(|time| time as u16).ok_or(Fault::BadArgument(at))
        };
        Ok(Self::Own(match way {
            Way::Success => return Ok(Self::Ours(Signal::Done)),
            Way::Error => return Ok(Self::Ours(Signal::Failed)),
            Way::Blink => {
                let (OneOf(Color(color)), length): (_, Text) = (values.argument(0)?, values.argument(1)?);
                // Momentum takes the beginning of either word too, and there are scripts with "s".
                let milliseconds = match values.text(length) {
                    b"" => return Err(Fault::BadArgument(1)),
                    word if b"short".starts_with(word) => 10,
                    word if b"long".starts_with(word) => 100,
                    _ => return Err(Fault::BadArgument(1)),
                };
                Sign::Light { color, milliseconds }
            }
            Way::Vibrate => Sign::Vibration { milliseconds: time(0)? },
            Way::Tone => {
                let hertz: u32 = values.argument(0)?;
                let hertz = Some(hertz).filter(|hertz| HEARD.contains(hertz)).ok_or(Fault::BadArgument(0))?;
                Sign::Tone { hertz: hertz as u16, milliseconds: time(1)? }
            }
            Way::Light => Sign::Display { is_lit: values.argument(0)? },
        }))
    }

    fn length(self) -> u64 {
        match self {
            Self::Ours(signal) => signal.pattern().length().into(),
            Self::Own(
                Sign::Light { milliseconds, .. } | Sign::Vibration { milliseconds } | Sign::Tone { milliseconds, .. },
            ) => milliseconds.into(),
            Self::Own(Sign::Display { .. }) => 0,
        }
    }
}

/// The [`Person`] for as long as a script runs. What it said is over when the script stops.
pub struct Voice<'a> {
    person: &'a dyn Person,
    has_said: Cell<bool>,
}

impl<'a> Voice<'a> {
    pub const fn new(person: &'a dyn Person) -> Self {
        Self { person, has_said: Cell::new(false) }
    }

    fn say(&self, saying: Saying) {
        self.has_said.set(true);
        match saying {
            Saying::Ours(signal) => self.person.signal(signal),
            Saying::Own(sign) => self.person.own(sign),
        }
    }
}

impl Drop for Voice<'_> {
    fn drop(&mut self) {
        if self.has_said.get() {
            self.person.quiet();
        }
    }
}

/// What a script asked for and was not given yet.
pub struct Signals {
    /// The oldest first, each with the time when it begins.
    waiting: [Option<(u64, Saying)>; Self::MOST + 1],
    count: usize,
    /// When the last one is over.
    ends: u64,
    /// How the script wants the light of the display.
    display: Option<bool>,
}

impl Signals {
    /// With more than these the script stands still, as in Momentum.
    const MOST: usize = 8;

    pub const fn new() -> Self {
        Self { waiting: [None; _], count: 0, ends: 0, display: None }
    }

    /// Says this after all that was asked before. Gives the time until which the script has to stand still, if it asked for
    /// too much.
    pub fn add(&mut self, saying: Saying, now: u64) -> Option<u64> {
        let begins = self.ends.max(now);
        if let Some(place) = self.waiting.get_mut(self.count) {
            *place = Some((begins, saying));
            self.count += 1;
            self.ends = begins + saying.length();
        }
        self.next().filter(|_| self.count > Self::MOST)
    }

    /// Gives what has to be heard by now, and the time of the next one.
    pub fn go(&mut self, now: u64, voice: &Voice<'_>) -> Option<u64> {
        if let Some(is_lit) = self.display.filter(|_| !voice.has_said.get()) {
            // The script was paused, and the display was as it always is.
            voice.say(Saying::Own(Sign::Display { is_lit }));
        }
        while let Some((_, saying)) = self.waiting[0].take_if(|(begins, _)| *begins <= now) {
            self.waiting.rotate_left(1);
            self.count -= 1;
            if let Saying::Own(Sign::Display { is_lit }) = saying {
                self.display = Some(is_lit);
            }
            voice.say(saying);
        }
        self.next()
    }

    fn next(&self) -> Option<u64> {
        self.waiting[0].map(|(begins, _)| begins)
    }

    /// When the last one is over, if it is not yet.
    pub fn end(&self, now: u64) -> Option<u64> {
        Some(self.ends).filter(|ends| *ends > now || self.count > 0)
    }
}
