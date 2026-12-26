// SPDX-License-Identifier: GPL-3.0-only

use core::str;
use oxiflipper_stays::Stays;

use crate::Value;
use crate::value::ends_word;

/// Cuts text into lines as it comes, in pieces of any size.
///
/// A line that is longer than `ROOM` comes in several parts, cut between two words, and each of them has the key. So a
/// list of thousands of numbers is read in the same memory as a name.
#[derive(Debug)]
pub struct Reader<const ROOM: usize = 256> {
    bytes: [u8; ROOM],
    marks: Marks,
}

/// Where things are in the bytes of a [`Reader`]. It does the work for one of any size, so that a program has it once.
#[derive(Debug)]
struct Marks {
    length: usize,
    /// How long the key of this line is. In every part but the first, it is kept at the start with its colon.
    key: Option<usize>,
    is_first: bool,
    is_torn: bool,
    given: Option<Given>,
    place: Place,
}

/// What the last part took. It is only let go when the next one is asked for.
#[derive(Clone, Copy, Debug)]
struct Given {
    from: usize,
    to: usize,
    closes: bool,
    tears: bool,
}

/// A place in a file where a line starts, to come back to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Place {
    /// In bytes from the start of the file.
    pub offset: u32,
    /// The first line is 1.
    pub line: u32,
}

/// A line, or a part of one that is too long.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    /// None for a comment, an empty line, and whatever else has no key.
    pub field: Option<Field<'a>>,
    /// The same text as in the file, byte by byte and with the end of the line, for whoever only passes it on.
    pub raw: &'a [u8],
    /// Where `raw` starts.
    pub place: Place,
    pub is_first: bool,
    pub is_last: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Field<'a> {
    pub key: &'a str,
    pub value: Value<'a>,
}

impl Place {
    pub const START: Self = Self { offset: 0, line: 1 };
}

impl Part<'_> {
    /// The offset of the first byte after it.
    pub fn end(&self) -> u32 {
        self.place.offset + self.raw.len() as u32
    }
}

impl<const ROOM: usize> Default for Reader<ROOM> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const ROOM: usize> Reader<ROOM> {
    pub const fn new() -> Self {
        Self::at(Place::START)
    }

    /// Reads on from a line that was seen before. The first text it is given is the one at that offset.
    pub const fn at(place: Place) -> Self {
        const { assert!(ROOM >= 8, "a line needs some room") };
        let marks = Marks { length: 0, key: None, is_first: true, is_torn: false, given: None, place };
        Self { bytes: [0; ROOM], marks }
    }

    /// Takes from the start of `text` what it needs for the next part. When there is none, it took everything and waits
    /// for more.
    pub fn next(&mut self, text: &mut &[u8]) -> Option<Part<'_>> {
        self.marks.next(&mut self.bytes, text)
    }

    /// The last line, when the text is over and it has no end of its own.
    pub fn finish(&mut self) -> Option<Part<'_>> {
        self.marks.finish(&mut self.bytes)
    }
}

impl Marks {
    fn next<'b>(&mut self, bytes: &'b mut [u8], text: &mut &[u8]) -> Option<Part<'b>> {
        self.let_go(bytes);
        let free = &mut bytes[self.length..];
        let fits = text.len().min(free.len());
        let end = text[..fits].iter().position(|byte| *byte == b'\n');
        let (now, later) = text.split_at(end.map_or(fits, |at| at + 1));
        free[..now.len()].copy_from_slice(now);
        self.length += now.len();
        *text = later;
        (end.is_some() || self.length == bytes.len()).then(|| self.give(bytes, end.is_some()))
    }

    fn finish<'b>(&mut self, bytes: &'b mut [u8]) -> Option<Part<'b>> {
        self.let_go(bytes);
        (self.length > 0 || !self.is_first).then(|| self.give(bytes, true))
    }

    fn give<'b>(&mut self, bytes: &'b [u8], closes: bool) -> Part<'b> {
        if self.is_first {
            // There is always room for the value behind it.
            self.key = key_in(&bytes[..self.length], bytes.len() / 2);
        }
        let from = self.kept();
        // Only the space that belongs to the colon. A name may start with one of its own.
        let value = match self.key {
            Some(key) if self.is_first && bytes[key + 1..self.length].starts_with(b" ") => key + 2,
            Some(key) => key + 1,
            None => from,
        };
        let cut = match self.key {
            Some(_) if !closes => bytes[value..self.length].iter().rposition(|byte| ends_word(*byte)),
            _ => None,
        };
        let to = cut.map_or(self.length, |at| value + at + 1);
        let given = Given { from, to, closes, tears: !closes && cut.is_none() };
        self.given = Some(given);

        let mut text = &bytes[value..to];
        if closes {
            text = text.strip_suffix(b"\n").unwrap_or(text);
            text = text.strip_suffix(b"\r").unwrap_or(text);
        }
        let is_torn = self.is_torn || given.tears;
        let value = Value::new(text, self.place.line, self.is_first, closes, is_torn);
        Part {
            field: self.key.and_then(|length| str::from_utf8(&bytes[..length]).ok()).map(|key| Field { key, value }),
            raw: &bytes[from..to],
            place: self.place,
            is_first: self.is_first,
            is_last: closes,
        }
    }

    fn let_go(&mut self, bytes: &mut [u8]) {
        let Some(Given { from, to, closes, tears }) = self.given.take() else { return };
        self.place.offset += (to - from) as u32;
        self.is_first = closes;
        self.is_torn = tears;
        if closes {
            self.place.line += 1;
            self.length = 0;
        } else {
            let kept = self.kept();
            bytes.copy_within(to..self.length, kept);
            self.length = kept + self.length - to;
        }
    }

    /// How much at the start belongs to an earlier part.
    fn kept(&self) -> usize {
        if self.is_first { 0 } else { self.key.map_or(0, |key| key + 1) }
    }
}

fn key_in(line: &[u8], longest: usize) -> Option<usize> {
    let length = line.iter().take(longest + 1).position(|byte| *byte == b':')?;
    let is_key = length > 0 && line[0] != b'#' && str::from_utf8(&line[..length]).is_ok();
    is_key.then_some(length)
}

/// Goes through a text that is in memory as a whole.
pub fn parts<E>(mut text: &[u8], mut each: impl FnMut(Part<'_>) -> Result<(), E>) -> Result<(), E> {
    let mut reader = Reader::<256>::new();
    while let Some(part) = reader.next(&mut text) {
        each(part)?;
    }
    reader.finish().map_or(Ok(()), each)
}
