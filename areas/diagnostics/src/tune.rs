// SPDX-License-Identifier: GPL-3.0-only

//! A tune as a text, in RTTTL: "Test:d=8,o=5,b=120:c,e,g,2c6". It comes letter by letter, so a file of any length can be
//! played, and a mistake says where it is.

use oxiflipper_ui::Stays;
use oxiflipper_design::Text;

/// What the device plays by itself: up a scale, and a chord.
pub const TEST: &str = "Test:d=8,o=5,b=140:c,d,e,f,g,a,b,4c6,p,c,e,g,2c6";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note {
    /// Nothing for a pause.
    pub hertz: Option<u16>,
    pub milliseconds: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Mistake {
    /// Where, in letters from 1 on.
    pub at: u32,
    /// What is there.
    pub letters: Text<16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Name,
    Defaults,
    Notes,
}

pub struct Tune {
    part: Part,
    word: Text<16>,
    /// Where the word begins.
    begins: u32,
    letters: u32,
    duration: u32,
    octave: u32,
    beats: u32,
}

/// Of the octave 8, in hundredths of a hertz. Each octave under it is half of that.
const SCALE: [u32; 12] =
    [418_601, 443_492, 469_864, 497_803, 527_404, 558_765, 591_991, 627_193, 664_488, 704_000, 745_862, 790_213];

impl Default for Tune {
    /// With what counts when a tune does not say it.
    fn default() -> Self {
        Self { part: Part::Name, word: Text::default(), begins: 0, letters: 0, duration: 4, octave: 6, beats: 63 }
    }
}

impl Tune {
    /// Gives a note when this byte ends one.
    pub fn feed(&mut self, byte: u8) -> Result<Option<Note>, Mistake> {
        // The first byte of a letter counts for all of it.
        self.letters = self.letters.saturating_add(u32::from(byte & 0xC0 != 0x80));
        match (self.part, byte) {
            (Part::Name, b':') => {
                self.part = Part::Defaults;
                Ok(None)
            }
            (Part::Name, _) => Ok(None),
            (_, byte) if byte.is_ascii_whitespace() => Ok(None),
            (Part::Defaults, b',' | b':') => {
                self.read_default()?;
                self.part = if byte == b':' { Part::Notes } else { Part::Defaults };
                Ok(None)
            }
            (Part::Notes, b',') => self.read_note(),
            (_, byte) => {
                if self.word.as_str().is_empty() {
                    self.begins = self.letters;
                }
                let letter = if byte.is_ascii_graphic() { char::from(byte) } else { '?' };
                if self.word.push(letter.to_ascii_lowercase()) { Ok(None) } else { Err(self.mistake()) }
            }
        }
    }

    /// The last note has nothing after it.
    pub fn finish(&mut self) -> Result<Option<Note>, Mistake> {
        if self.part != Part::Notes {
            self.begins = self.letters;
            return Err(self.mistake());
        }
        self.read_note()
    }

    fn mistake(&self) -> Mistake {
        Mistake { at: self.begins, letters: self.word.clone() }
    }

    fn read_default(&mut self) -> Result<(), Mistake> {
        let mistake = self.mistake();
        let word = core::mem::take(&mut self.word);
        if word.as_str().is_empty() {
            return Ok(());
        }
        let Some((name, value)) = word.as_str().split_once('=') else { return Err(mistake) };
        match (name, value.parse::<u32>().ok()) {
            ("d", Some(number @ 1..=128)) => self.duration = number,
            ("o", Some(number @ 0..=9)) => self.octave = number,
            ("b", Some(number @ 1..=999)) => self.beats = number,
            // How often it is played again, and how long its notes are held.
            ("l" | "s", _) => {}
            _ => return Err(mistake),
        }
        Ok(())
    }

    fn read_note(&mut self) -> Result<Option<Note>, Mistake> {
        let mistake = self.mistake();
        let word = core::mem::take(&mut self.word);
        if word.as_str().is_empty() {
            return Ok(None);
        }
        self.note(word.as_str()).map(Some).ok_or(mistake)
    }

    fn note(&self, word: &str) -> Option<Note> {
        let letter = word.find(|letter: char| !letter.is_ascii_digit())?;
        let (duration, rest) = word.split_at(letter);
        let duration = if duration.is_empty() { self.duration } else { duration.parse().ok()? };
        let step = match rest.as_bytes().first()? {
            b'c' => Some(0),
            b'd' => Some(2),
            b'e' => Some(4),
            b'f' => Some(5),
            b'g' => Some(7),
            b'a' => Some(9),
            b'b' | b'h' => Some(11),
            b'p' => None,
            _ => return None,
        };
        let rest = rest.get(1..)?;
        let (sharp, rest) = rest.strip_prefix('#').map_or((0, rest), |rest| (1, rest));
        // The dot comes before the octave or after it.
        let octave = rest.trim_matches('.');
        let dots = rest.len() - octave.len();
        let octave: u32 = if octave.is_empty() { self.octave } else { octave.parse().ok()? };
        if !(1..=128).contains(&duration) || octave > 9 || dots > 3 {
            return None;
        }
        let whole = 240_000 / self.beats / duration;
        // Each dot adds half of what the one before added.
        let milliseconds = whole * 2 - (whole >> dots);
        let hertz = step.and_then(|step: usize| {
            let step = step + sharp;
            // So many octaves under 10.
            let under = 10 - octave - (step / 12) as u32;
            u16::try_from((((SCALE[step % 12] * 4) >> under) + 50) / 100).ok()
        });
        Some(Note { hertz, milliseconds: milliseconds.max(1) })
    }
}

/// Whether all of it can be played, and how many milliseconds that takes.
pub fn length(text: &str) -> Result<u32, Mistake> {
    let mut tune = Tune::default();
    let mut length = 0_u32;
    for byte in text.bytes() {
        length = length.saturating_add(tune.feed(byte)?.map_or(0, |note| note.milliseconds));
    }
    Ok(length.saturating_add(tune.finish()?.map_or(0, |note| note.milliseconds)))
}
