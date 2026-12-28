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

    /// The end of a text, for one that says the most there, such as the path of a file.
    pub fn end_of(text: &str) -> Self {
        let mut line = Self::EMPTY;
        line.push(text.get(text.ceil_char_boundary(text.len().saturating_sub(ROOM))..).unwrap_or_default());
        line
    }

    /// From memory that may hold anything. Bytes that are no letters end it.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut line = Self::EMPTY;
        let letters = match str::from_utf8(bytes) {
            Ok(letters) => letters,
            Err(error) => str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
        };
        line.push(letters);
        line
    }

    pub fn push(&mut self, text: &str) {
        let fits = &text.as_bytes()[..text.floor_char_boundary(ROOM - self.length)];
        self.bytes[self.length..][..fits.len()].copy_from_slice(fits);
        self.length += fits.len();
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
