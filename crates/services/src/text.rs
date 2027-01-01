// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Write as _};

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
        let _ = line.any().write_fmt(text);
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
        line.push(text.get(text.ceil_char_boundary(text.len().saturating_sub(ROOM))..).unwrap_or_default());
        line
    }

    /// From memory that may hold anything, which `fill` puts there. It has at most `length` bytes, and one that is no letter
    /// ends it.
    pub(crate) fn filled(length: usize, fill: impl FnOnce(&mut [u8])) -> Self {
        let mut line = Self::EMPTY;
        fill(&mut line.bytes);
        line.any().keep(length);
        line
    }

    pub fn push(&mut self, text: &str) {
        self.any().push(text);
    }

    pub fn as_str(&self) -> &str {
        letters(&self.bytes, self.length)
    }

    fn any(&mut self) -> Any<'_> {
        Any { bytes: &mut self.bytes, length: &mut self.length }
    }
}

/// A text of any size, so that what fills one is there once, and not again for each size.
struct Any<'t> {
    bytes: &'t mut [u8],
    length: &'t mut usize,
}

impl Any<'_> {
    fn push(&mut self, text: &str) {
        let room = self.bytes.get_mut(*self.length..).unwrap_or_default();
        let fits = text.floor_char_boundary(room.len());
        room.iter_mut().zip(text.as_bytes().iter().take(fits)).for_each(|(to, byte)| *to = *byte);
        *self.length += fits;
    }

    /// Keeps the letters that are there, and so many bytes at most.
    fn keep(&mut self, length: usize) {
        *self.length = letters(self.bytes, length).len();
        self.bytes.iter_mut().skip(*self.length).for_each(|byte| *byte = 0);
    }
}

impl fmt::Write for Any<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text);
        Ok(())
    }
}

/// These bytes up to the first one that is no letter.
fn letters(bytes: &[u8], length: usize) -> &str {
    let bytes = bytes.get(..length).unwrap_or_default();
    match str::from_utf8(bytes) {
        Ok(letters) => letters,
        Err(error) => str::from_utf8(bytes.get(..error.valid_up_to()).unwrap_or_default()).unwrap_or_default(),
    }
}

impl<const ROOM: usize> fmt::Write for Text<ROOM> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text);
        Ok(())
    }

    fn write_fmt(&mut self, text: fmt::Arguments<'_>) -> fmt::Result {
        self.any().write_fmt(text)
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
