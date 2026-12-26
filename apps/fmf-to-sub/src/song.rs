// SPDX-License-Identifier: GPL-3.0-only

//! A song in its file: the Flipper Music Format, or a text with a ringtone in it, `Rick:d=4,o=5,b=120:8f#.,p,16a3`. Both
//! write their notes in the same way.

use oxiflipper_files::{Error, Fault as Wrong, Field, Part, Reader, Value};
use oxiflipper_kit::{Fault, Files};

const FMF: &str = "Flipper Music Format";
/// How far into a file its notes begin at most, so that a file of any size that is no song is known as one at once.
const FURTHEST: u32 = 4096;

/// What holds for a note that does not say it itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tempo {
    /// Beats in a minute. A beat is a quarter.
    pub beats: u32,
    /// 4 is a quarter.
    pub duration: u32,
    pub octave: u32,
}

/// Where the notes are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Song {
    pub tempo: Tempo,
    pub notes: u32,
    /// They are over at the end of the line, and not of the file.
    pub is_one_line: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note {
    /// From A to G, or P for a pause.
    pub letter: u8,
    pub is_sharp: bool,
    /// Half as long again.
    pub has_dot: bool,
    pub duration: Option<u32>,
    pub octave: Option<u32>,
}

impl Default for Tempo {
    fn default() -> Self {
        Self { beats: 120, duration: 4, octave: 5 }
    }
}

impl Tempo {
    /// Nothing lasts for ever, and a division by zero is not a note.
    fn check(self, line: u32) -> Result<Self, Error> {
        let is_right = self.beats > 0 && self.duration > 0;
        if is_right { Ok(self) } else { Err(Error { line, fault: Wrong::OutOfRange }) }
    }
}

impl Song {
    pub fn open(files: &mut dyn Files, name: &str) -> Result<Self, Fault> {
        let mut reader = Reader::<256>::new();
        let mut format = Fields::default();
        let mut from = 0;
        while from < FURTHEST {
            let mut piece = [0; 128];
            let count = files.read(name, from, &mut piece)?;
            from += count as u32;
            let mut text = &piece[..count];
            while let Some(part) = reader.next(&mut text) {
                if let Some(song) = format.read(&part)? {
                    return Ok(song);
                }
            }
            if count == 0 {
                if let Some(part) = reader.finish()
                    && let Some(song) = format.read(&part)?
                {
                    return Ok(song);
                }
                break;
            }
        }
        // A file that says what it is, and is no ringtone.
        match format.kind {
            Kind::Unknown => Self::ringtone(files, name),
            Kind::Fmf => Err(Error { line: format.line, fault: Wrong::Missing("Notes") }.into()),
        }
    }

    /// What is before the first colon is the name, and before the second one is how to play it.
    fn ringtone(files: &mut dyn Files, name: &str) -> Result<Self, Fault> {
        let mut tempo = Tempo::default();
        let (mut colons, mut key, mut number, mut line) = (0, 0, None::<u32>, 1);
        let mut piece = [0; 128];
        for from in (0..FURTHEST).step_by(piece.len()) {
            let count = files.read(name, from, &mut piece)?;
            for (at, byte) in piece[..count].iter().enumerate() {
                match (colons, byte) {
                    (1, b'0'..=b'9') => {
                        let digit = u32::from(byte - b'0');
                        number = number.map(|number| number.saturating_mul(10).saturating_add(digit));
                    }
                    (1, b'=') => number = Some(0),
                    (1, b',' | b':') => {
                        match (key, number.take()) {
                            (b'd' | b'D', Some(number)) => tempo.duration = number,
                            (b'o' | b'O', Some(number)) => tempo.octave = number,
                            (b'b' | b'B', Some(number)) => tempo.beats = number,
                            _ => {}
                        }
                        if *byte == b':' {
                            let notes = from + at as u32 + 1;
                            return Ok(Self { tempo: tempo.check(line)?, notes, is_one_line: false });
                        }
                    }
                    (1, letter) if letter.is_ascii_alphabetic() => key = *letter,
                    (_, b':') => colons += 1,
                    (_, b'\n') => line += 1,
                    _ => {}
                }
            }
            if count < piece.len() {
                break;
            }
        }
        Err(Error { line, fault: Wrong::OtherKind }.into())
    }
}

#[derive(Default)]
enum Kind {
    #[default]
    Unknown,
    Fmf,
}

/// The lines of the Flipper Music Format up to its notes.
#[derive(Default)]
struct Fields {
    kind: Kind,
    line: u32,
    tempo: Tempo,
}

impl Fields {
    fn read(&mut self, part: &Part<'_>) -> Result<Option<Song>, Error> {
        self.line = part.place.line;
        let Some(Field { key, value }) = part.field else { return Ok(None) };
        let number = |value: Value<'_>| value.numbers().one();
        match (key, &self.kind) {
            ("Filetype", Kind::Unknown) if value.text()? == FMF => self.kind = Kind::Fmf,
            ("Filetype", Kind::Unknown) => return Err(value.error(Wrong::OtherKind)),
            ("BPM", Kind::Fmf) => self.tempo.beats = number(value)?,
            ("Duration", Kind::Fmf) => self.tempo.duration = number(value)?,
            ("Octave", Kind::Fmf) => self.tempo.octave = number(value)?,
            ("Notes", Kind::Fmf) => {
                let notes = part.place.offset + "Notes:".len() as u32;
                return Ok(Some(Song { tempo: self.tempo.check(self.line)?, notes, is_one_line: true }));
            }
            _ => {}
        }
        Ok(None)
    }
}

/// Finds the notes in the letters of a song, given one by one. What makes no sense is skipped.
#[derive(Clone, Copy, Default, Debug)]
pub struct Notes {
    /// It comes before the letter.
    duration: Option<u32>,
    note: Option<(Note, After)>,
}

/// What came last of a note, which says what can still come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum After {
    Letter,
    Sharp,
    Dot,
    Octave,
    /// A dot after the octave, and then it is over.
    Last,
}

impl Notes {
    /// Gives the note that ends before this letter.
    pub fn feed(&mut self, letter: u8) -> Option<Note> {
        if let Some((note, after)) = &mut self.note {
            match (letter, *after) {
                (b'#', After::Letter) => (note.is_sharp, *after) = (true, After::Sharp),
                (b'.', After::Letter | After::Sharp) => (note.has_dot, *after) = (true, After::Dot),
                (b'.', After::Octave) => (note.has_dot, *after) = (true, After::Last),
                (b'0'..=b'9', After::Letter | After::Sharp | After::Dot | After::Octave) => {
                    (note.octave, *after) = (Some(longer(note.octave, letter)), After::Octave);
                }
                _ => {
                    let over = self.finish();
                    self.begin(letter);
                    return over;
                }
            }
        } else {
            self.begin(letter);
        }
        None
    }

    /// The one at the end of the song.
    pub fn finish(&mut self) -> Option<Note> {
        self.note.take().map(|(note, _)| note)
    }

    fn begin(&mut self, letter: u8) {
        match letter.to_ascii_uppercase() {
            digit @ b'0'..=b'9' => self.duration = Some(longer(self.duration, digit)),
            letter @ (b'A'..=b'G' | b'P') => {
                // It lasts for a part of a beat, and not for none of it.
                let duration = self.duration.take().filter(|duration| *duration > 0);
                let note = Note { letter, is_sharp: false, has_dot: false, duration, octave: None };
                self.note = Some((note, After::Letter));
            }
            _ => {}
        }
    }
}

fn longer(number: Option<u32>, digit: u8) -> u32 {
    number.unwrap_or(0).saturating_mul(10).saturating_add(u32::from(digit - b'0'))
}
