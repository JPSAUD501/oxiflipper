// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt, ops::Deref, str};

/// A text of at most so many bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
}

impl<const ROOM: usize> Text<ROOM> {
    pub const EMPTY: Self = Self { bytes: [0; ROOM], length: 0 };

    /// The parts one after the other. None when they do not fit.
    pub fn of(parts: &[&str]) -> Option<Self> {
        let mut text = Self::EMPTY;
        for part in parts {
            text.push(part)?;
        }
        Some(text)
    }

    fn push(&mut self, part: &str) -> Option<()> {
        self.bytes.get_mut(self.length..self.length + part.len())?.copy_from_slice(part.as_bytes());
        self.length += part.len();
        Some(())
    }
}

/// What does not fit is an error, and nothing of it is there.
impl<const ROOM: usize> fmt::Write for Text<ROOM> {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        self.push(part).ok_or(fmt::Error)
    }
}

impl<const ROOM: usize> Default for Text<ROOM> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<const ROOM: usize> Deref for Text<ROOM> {
    type Target = str;

    fn deref(&self) -> &str {
        // Only whole texts were put in, so it always is one.
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl<const ROOM: usize> fmt::Debug for Text<ROOM> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}
