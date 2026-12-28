// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// A text of at most this many bytes. What does not fit is cut off, between two letters.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
}

impl<const ROOM: usize> Text<ROOM> {
    pub const EMPTY: Self = Self { bytes: [0; ROOM], length: 0 };

    pub fn from_format(text: fmt::Arguments<'_>) -> Self {
        let mut line = Self::EMPTY;
        // It only fails when something inside `text` does, and then what came before that is still worth having.
        let _ = fmt::write(&mut line, text);
        line
    }

    /// The start of a text, or all of it.
    pub fn start_of(text: &str) -> Self {
        let mut line = Self::EMPTY;
        line.push(text);
        line
    }

    /// The end of a text, for one that says the most there, such as the path of a file.
    pub fn end_of(text: &str) -> Self {
        let mut line = Self::EMPTY;
        line.push(&text[text.ceil_char_boundary(text.len().saturating_sub(ROOM))..]);
        line
    }

    /// From memory that may hold anything, which `fill` puts there. It has at most `length` bytes, and one that is no letter
    /// ends it.
    pub(crate) fn filled(length: usize, fill: impl FnOnce(&mut [u8])) -> Self {
        let mut line = Self::EMPTY;
        fill(&mut line.bytes);
        line.length = letters(&mut line.bytes, length);
        line
    }

    pub fn push(&mut self, text: &str) {
        self.length += put(&mut self.bytes[self.length..], text);
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl<const ROOM: usize> fmt::Write for Text<ROOM> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text);
        Ok(())
    }
}

impl<const ROOM: usize> fmt::Display for Text<ROOM> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<const ROOM: usize> fmt::Debug for Text<ROOM> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}

/// These are one for all lengths of a text, because the firmware has many of them.
#[inline(never)]
fn put(room: &mut [u8], text: &str) -> usize {
    let fits = &text.as_bytes()[..text.floor_char_boundary(room.len())];
    room[..fits.len()].copy_from_slice(fits);
    fits.len()
}

/// How many of these bytes are letters, from the first one on. The others go.
#[inline(never)]
fn letters(bytes: &mut [u8], length: usize) -> usize {
    let length = length.min(bytes.len());
    let length = str::from_utf8(&bytes[..length]).map_or_else(|error| error.valid_up_to(), str::len);
    bytes[length..].fill(0);
    length
}
