// SPDX-License-Identifier: GPL-3.0-only

//! Long texts, of which a part at a time is told, and what a script printed.

use core::ops::Range;

use oxiflipper_design::Text;
use oxiflipper_ports::Stopped;

use super::card::Says;
use crate::work::{END, Found, Piece, ROOM};

/// A little less than the screen has room for.
const MOST: usize = ROOM - 24;

/// How far before a place a line is looked for that begins there.
pub const BACK: usize = 200;

/// The start of these bytes that is text, for as long as it is.
pub fn utf8(bytes: &[u8]) -> &str {
    match str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
    }
}

/// As much of these bytes as there is room for.
pub fn cut<const BYTES: usize>(bytes: &[u8]) -> Text<BYTES> {
    Text::of(utf8(&bytes[..bytes.len().min(BYTES)]))
}

/// A long text, wherever it is.
pub trait Long {
    /// The bytes that are at hand.
    fn range(&self) -> Range<usize>;

    /// Only of a place that is at hand.
    fn byte(&self, at: usize) -> u8;

    /// Whether something ends or begins here that is more than a part of a letter.
    fn is_between(&self, at: usize) -> bool {
        !self.range().contains(&at) || self.byte(at) & 0xc0 != 0x80
    }

    /// Where the first line begins that has its start in here.
    fn line(&self, mut range: Range<usize>) -> Option<usize> {
        range.find(|at| self.byte(*at) == b'\n').map(|at| at + 1)
    }
}

impl Long for &[u8] {
    fn range(&self) -> Range<usize> {
        0..self.len()
    }

    fn byte(&self, at: usize) -> u8 {
        self[at]
    }
}

/// The part of a text that is told when this place has to be in it. It begins with a line and ends with one, if they are
/// not too long for that.
pub fn part(text: &dyn Long, look: u32) -> Range<usize> {
    let Range { start: first, end: whole } = text.range();
    let start = if whole - first <= MOST {
        first
    } else {
        // At the end there is as much as there is room for.
        let place = if look == END { whole - MOST + BACK } else { (look as usize).clamp(first, whole) };
        let least = place.saturating_sub(BACK).max(first);
        if least == first {
            first
        } else {
            let letter = || (least..place).find(|at| text.is_between(*at)).unwrap_or(place);
            text.line(least..place).unwrap_or_else(letter)
        }
    };
    let most = start + MOST;
    if most >= whole {
        return start..whole;
    }
    let is_end = |at: &usize| text.byte(at - 1) == b'\n';
    let line = (start + MOST / 2..=most).rev().find(is_end);
    start..line.or_else(|| (start..=most).rev().find(|at| text.is_between(*at))).unwrap_or(most)
}

/// Tells these bytes of a text, and that this is all of them. What is no text has a mark in its place.
pub fn tell_part(says: Says<'_>, text: &dyn Long, range: Range<usize>, whole: usize) -> Result<(), Stopped> {
    let from = range.start as u32;
    let mut at = range.start;
    while at < range.end {
        let mut bytes = [0; 200];
        let count = bytes.len().min(range.end - at);
        for (byte, place) in bytes[..count].iter_mut().zip(at..) {
            *byte = text.byte(place);
        }
        let told = utf8(&bytes[..count]);
        // One mark for each byte, so that every place in the text stays where it is.
        let (piece, used) = if told.is_empty() { (Piece::of("?"), 1) } else { (Piece::of(told), told.len()) };
        says.fact(Found::Text(piece))?;
        at += used;
    }
    says.fact(Found::TextEnds { from, whole: whole as u32 })
}

/// What a script printed. The last of it stays, as much as there is memory for.
pub struct Printed<'p> {
    bytes: &'p mut [u8],
    /// How much it was altogether.
    whole: usize,
}

impl<'p> Printed<'p> {
    pub const fn new(bytes: &'p mut [u8]) -> Self {
        Self { bytes, whole: 0 }
    }

    pub const fn clear(&mut self) {
        self.whole = 0;
    }

    pub const fn count(&self) -> usize {
        self.whole
    }

    pub fn write(&mut self, bytes: &[u8]) {
        let kept = self.bytes.len();
        for byte in bytes {
            if let Some(place) = self.whole.checked_rem(kept).and_then(|at| self.bytes.get_mut(at)) {
                *place = *byte;
            }
            self.whole += 1;
        }
    }

    /// Begins another line, with a mark before it.
    pub fn new_line(&mut self, mark: &str) {
        self.write(if self.whole == 0 { b"" } else { b"\n" });
        self.write(mark.as_bytes());
    }
}

impl Long for Printed<'_> {
    fn range(&self) -> Range<usize> {
        self.whole.saturating_sub(self.bytes.len())..self.whole
    }

    fn byte(&self, at: usize) -> u8 {
        self.bytes[at % self.bytes.len()]
    }
}
