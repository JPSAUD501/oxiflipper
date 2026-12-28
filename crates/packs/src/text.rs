// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use core::str;

use oxiflipper_stays::Stays;

/// A text of up to `ROOM` bytes.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub struct Text<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: u8,
}

impl<const ROOM: usize> Text<ROOM> {
    pub(crate) const EMPTY: Self = Self { bytes: [0; ROOM], length: 0 };

    /// None when it does not fit.
    pub fn new(text: &str) -> Option<Self> {
        let mut new = Self::EMPTY;
        new.bytes.get_mut(..text.len())?.copy_from_slice(text.as_bytes());
        new.length = u8::try_from(text.len()).ok()?;
        Some(new)
    }

    /// The same text, with the end of a line wherever the file has `\n` in two letters.
    pub(crate) fn with_lines(mut self) -> Self {
        let mut length = 0;
        let mut from = 0;
        while from < usize::from(self.length) {
            let is_end = self.bytes[from..usize::from(self.length)].starts_with(b"\\n");
            self.bytes[length] = if is_end { b'\n' } else { self.bytes[from] };
            from += if is_end { 2 } else { 1 };
            length += 1;
        }
        self.length = length as u8;
        self
    }

    pub fn as_str(&self) -> &str {
        // It was made from a `str`, and only whole letters of it changed.
        str::from_utf8(&self.bytes[..usize::from(self.length)]).unwrap_or_default()
    }
}

impl<const ROOM: usize> fmt::Debug for Text<ROOM> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}
