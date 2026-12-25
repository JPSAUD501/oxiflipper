// SPDX-License-Identifier: GPL-3.0-only

//! Songs in the two formats that the Flipper plays: its own FMF, and the RTTTL of old phones. A song is read from its
//! file as it plays, so it may be as long as it likes. How it sounds is up to whoever plays it.
//!
//! Whatever Momentum opens is opened here, with the same notes. Where it is wrong this is not: a rest is silent, the
//! defaults of an RTTTL are known by their letters and not by their order, and a dot counts on either side of the
//! octave.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod text;

use core::cell::Cell;

use oxiflipper_files::{Error, Fault, Header, Kind, Reader};

use text::Text;

const KINDS: &[Kind<()>] = &[Kind { name: "Flipper Music Format", versions: 0..=0, kind: () }];
const NOTES: &str = "Notes";
/// What Momentum takes: up to a 128th of a whole note, and this many octaves and dots.
const PARTS: u32 = 128;
const OCTAVES: u32 = 16;
const DOTS: u32 = 16;
/// What comes before the notes ends by here, or it is no song. So a large file of another kind is not read to its end.
const HEAD: u32 = 4096;
/// Nothing that long is a song either. It is more than Momentum has memory for.
const LONGEST: u32 = 65_536;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Fmf,
    Rtttl,
}

/// A song of which every note was read once, so nothing in it is a surprise halfway.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tune {
    /// How many notes it has, with the rests.
    pub count: u32,
    /// How long all of it takes.
    pub microseconds: u64,
    format: Format,
    defaults: Defaults,
    start: Place,
    line: u32,
}

/// What a note is when it does not say it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Defaults {
    /// Quarters of a whole note in a minute.
    tempo: u32,
    part: u32,
    octave: u32,
}

/// Where in the file the next note is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place(u32);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Note {
    /// The key of a piano as MIDI counts them, where 60 is the C in the middle and 69 the A of 440 Hz. None is a rest.
    pub key: Option<u8>,
    /// 4 is a quarter of a whole note, and 1 all of it.
    pub part: u8,
    /// Each one makes it half as long again.
    pub dots: u8,
    pub microseconds: u32,
}

/// Why a song could not be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble<E> {
    /// The file could not be read at all.
    Source(E),
    Content(Error),
}

/// Fills the bytes from this place of the file on, and says how many there were. None is the end.
pub type Read<'a, E> = dyn FnMut(u32, &mut [u8]) -> Result<usize, E> + 'a;

impl Format {
    /// Momentum tells them apart by the name, too.
    pub fn of(name: &str) -> Self {
        let end = name.len().checked_sub(4).and_then(|at| name.get(at..));
        if end.is_some_and(|end| end.eq_ignore_ascii_case(".fmf")) { Self::Fmf } else { Self::Rtttl }
    }
}

impl Tune {
    pub fn open<E>(format: Format, read: &mut Read<'_, E>) -> Result<Self, Trouble<E>> {
        let is_too_long = Cell::new(false);
        let read: &mut Read<'_, E> = &mut |from, into| {
            if from > LONGEST {
                is_too_long.set(true);
                return Ok(0);
            }
            read(from, into)
        };
        let mut tune = match format {
            Format::Fmf => Self::open_fmf(read)?,
            Format::Rtttl => Self::open_rtttl(read)?,
        };
        if tune.defaults.tempo == 0 {
            return Err(tune.wrong(Fault::OutOfRange));
        }
        let (mut place, mut notes) = (tune.start, [Note::default(); 16]);
        loop {
            match tune.notes(&mut place, &mut notes, read)? {
                0 if is_too_long.get() => return Err(tune.wrong(Fault::TooLong)),
                0 if tune.count == 0 => return Err(tune.wrong(Fault::Missing(NOTES))),
                0 => return Ok(tune),
                count => {
                    tune.count += count as u32;
                    tune.microseconds += notes[..count].iter().map(|note| u64::from(note.microseconds)).sum::<u64>();
                }
            }
        }
    }

    pub const fn start(&self) -> Place {
        self.start
    }

    /// Gives as many of the next notes as there is room for, and says how many. None is the end of the song.
    pub fn notes<E>(&self, place: &mut Place, into: &mut [Note], read: &mut Read<'_, E>) -> Result<usize, Trouble<E>> {
        let mut text = Text::new(read, place.0, self.format == Format::Fmf);
        let mut count = 0;
        for free in into {
            let Some(note) = self.note(&mut text)? else { break };
            *free = note;
            count += 1;
            *place = Place(text.place());
        }
        Ok(count)
    }

    fn open_fmf<E>(read: &mut Read<'_, E>) -> Result<Self, Trouble<E>> {
        let (mut header, mut reader) = (Header::new(KINDS), Reader::<64>::new());
        let (mut tempo, mut part, mut octave, mut notes) = (None, None, None, None);
        let (mut last_line, mut from) = (1, 0);
        loop {
            let mut piece = [0; 64];
            let count = read(from, &mut piece).map_err(Trouble::Source)?;
            from += count as u32;
            let mut text = &piece[..count];
            while let Some(found) = if count > 0 { reader.next(&mut text) } else { reader.finish() } {
                last_line = found.place.line;
                header.read(&found).map_err(Trouble::Content)?;
                let Some(field) = found.field.filter(|_| found.is_first && header.missing().is_none()) else {
                    continue;
                };
                // A line that is there twice counts the first time, as in every file.
                let number = match field.key {
                    "BPM" => &mut tempo,
                    "Duration" => &mut part,
                    "Octave" => &mut octave,
                    NOTES => {
                        let start = found.place.offset + NOTES.len() as u32 + 1;
                        notes.get_or_insert((Place(start), last_line));
                        continue;
                    }
                    _ => continue,
                };
                if number.is_none() {
                    *number = Some(field.value.numbers().one().map_err(Trouble::Content)?);
                }
            }
            let fault = match (header.missing(), tempo, part, octave, notes) {
                (None, Some(tempo), Some(part), Some(octave), Some((start, line))) => {
                    let defaults = Defaults { tempo, part, octave };
                    return Ok(Self { count: 0, microseconds: 0, format: Format::Fmf, defaults, start, line });
                }
                (Some(fault), ..) => fault,
                (_, None, ..) => Fault::Missing("BPM"),
                (_, _, None, ..) => Fault::Missing("Duration"),
                (_, _, _, None, _) => Fault::Missing("Octave"),
                (.., None) => Fault::Missing(NOTES),
            };
            if count == 0 || from > HEAD {
                return Err(Trouble::Content(Error { line: last_line, fault }));
            }
        }
    }

    /// `Name:d=4,o=5,b=100:notes`. What it does not say is as the format has it.
    fn open_rtttl<E>(read: &mut Read<'_, E>) -> Result<Self, Trouble<E>> {
        const OTHER: Error = Error { line: 1, fault: Fault::OtherKind };
        let mut defaults = Defaults { tempo: 63, part: 4, octave: 6 };
        let mut text = Text::new(read, 0, false);
        let (mut has_name, mut letter) = (false, None);
        loop {
            let byte = text.next()?;
            match byte.filter(|_| text.place() <= HEAD).ok_or(Trouble::Content(OTHER))? {
                b':' if has_name => break,
                b':' => has_name = true,
                _ if !has_name => {}
                b'=' => {
                    text.skip_space()?;
                    let number = text.number()?;
                    match letter {
                        Some(b'd') => defaults.part = number,
                        Some(b'o') => defaults.octave = number,
                        Some(b'b') => defaults.tempo = number,
                        // Some have more, such as how often to play it.
                        _ => {}
                    }
                }
                byte if byte.is_ascii_alphabetic() => letter = Some(byte.to_ascii_lowercase()),
                _ => {}
            }
        }
        let start = Place(text.place());
        Ok(Self { count: 0, microseconds: 0, format: Format::Rtttl, defaults, start, line: 1 })
    }

    /// A note is `8c#5.`: how long, which, how high, and its dots.
    fn note<E>(&self, text: &mut Text<'_, '_, E>) -> Result<Option<Note>, Trouble<E>> {
        text.skip_space()?;
        if text.peek()?.is_none() {
            return Ok(None);
        }
        let or = |number, default| if number == 0 { default } else { number };
        let part = or(text.number()?, self.defaults.part);
        let semitone = match text.next()?.map(|letter| letter.to_ascii_uppercase()) {
            Some(b'C') => Some(0),
            Some(b'D') => Some(2),
            Some(b'E') => Some(4),
            Some(b'F') => Some(5),
            Some(b'G') => Some(7),
            Some(b'A') => Some(9),
            Some(b'B') => Some(11),
            Some(b'P') => None,
            _ => return Err(self.wrong(Fault::Unknown)),
        };
        let is_sharp = text.take(b'#')? || text.take(b'_')?;
        let is_dot = |byte| byte == b'.';
        let early = text.skip(is_dot)?;
        let octave = or(text.number()?, self.defaults.octave);
        let dots = early.saturating_add(text.skip(is_dot)?);
        if !(1..=PARTS).contains(&part) || octave > OCTAVES || dots > DOTS {
            return Err(self.wrong(Fault::OutOfRange));
        }
        // Whatever else sticks to a note is dropped. Then comes a comma, or at least space.
        text.skip(|byte| byte != b',' && !byte.is_ascii_whitespace())?;
        text.skip_space()?;
        text.take(b',')?;

        // The octaves of MIDI begin one lower.
        let key = semitone.map(|semitone| ((octave + 1) * 12 + semitone + u32::from(is_sharp)) as u8);
        let plain = 240_000_000 / u64::from(self.defaults.tempo) / u64::from(part);
        let microseconds = u32::try_from((plain * 3_u64.pow(dots)) >> dots).unwrap_or(u32::MAX);
        Ok(Some(Note { key, part: part as u8, dots: dots as u8, microseconds }))
    }

    const fn wrong<E>(&self, fault: Fault) -> Trouble<E> {
        Trouble::Content(Error { line: self.line, fault })
    }
}

#[cfg(test)]
mod tests;
