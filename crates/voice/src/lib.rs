// SPDX-License-Identifier: GPL-3.0-only

//! A voice in the manner of the speech programs of 1982: a robot that reads a text aloud. Nothing here is recorded. The
//! letters become sounds by rules, the sounds become frames, and each frame is three waves and a little noise.
//!
//! [`Speech`] works out one phrase at a time, so a text of any length needs the same memory, and it starts at once.

#![no_std]
#![forbid(unsafe_code)]

mod english;
mod phrase;
mod portuguese;
mod reader;
mod rules;
mod sounds;
mod wave;

#[cfg(test)]
mod tests;

use phrase::Phrase;
use reader::Reader;
use wave::Wave;

/// Samples in a second.
pub const RATE: u32 = 22_050;
/// The most bytes of UTF-8 that one speech takes.
pub const LONGEST: usize = 255;

/// The language that a text is read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tongue {
    English,
    Portuguese,
}

/// What a voice sounds like, in the units of the program of 1982. The voice it came with is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    /// How long a sound lasts. More is slower.
    pub speed: u8,
    /// How long one pulse of the voice lasts. More is deeper.
    pub pitch: u8,
    /// How open the mouth is, where 128 leaves the first wave as it is.
    pub mouth: u8,
    /// How wide the throat is, where 128 leaves the second wave as it is.
    pub throat: u8,
    /// A voice that sings keeps its pitch, whatever sound it makes.
    pub sings: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Self { speed: 72, pitch: 64, mouth: 128, throat: 128, sings: false }
    }
}

/// A text on its way to being heard.
pub struct Speech {
    reader: Reader,
    phrase: Phrase,
    wave: Wave,
    is_done: bool,
}

impl Speech {
    /// `None` when the text is longer than [`LONGEST`], or has nothing to say.
    #[must_use]
    pub fn new(text: &str, tongue: Tongue, voice: Voice) -> Option<Self> {
        let reader = Reader::new(text, tongue)?;
        let mut speech = Self { reader, phrase: Phrase::new(), wave: Wave::new(voice), is_done: false };
        speech.next_phrase();
        (!speech.is_done).then_some(speech)
    }

    /// Writes the next samples and returns how many. Fewer than there is room for means that the speech is over.
    pub fn fill(&mut self, into: &mut [i16]) -> usize {
        let mut written = 0;
        while written < into.len() && !self.is_done {
            match self.wave.next(&self.phrase) {
                Some(sample) => {
                    into[written] = sample;
                    written += 1;
                }
                None => self.next_phrase(),
            }
        }
        written
    }

    /// How far it is, in hundredths of the text.
    #[must_use]
    pub fn percent(&self) -> u8 {
        if self.is_done {
            return 100;
        }
        let at = usize::from(self.wave.letter(&self.phrase));
        u8::try_from(at * 100 / self.reader.length().max(1)).unwrap_or(100).min(100)
    }

    fn next_phrase(&mut self) {
        self.wave.restart();
        self.is_done = !self.reader.phrase(&mut self.phrase);
    }
}
