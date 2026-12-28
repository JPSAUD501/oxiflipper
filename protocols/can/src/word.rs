// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// A name or a unit, as long as the file can have it.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Word {
    bytes: [u8; Word::LONGEST],
    length: u8,
}

impl Word {
    /// In bytes. Momentum's app reads no more of a value than this.
    pub const LONGEST: usize = 31;
    pub const EMPTY: Self = Self { bytes: [0; Self::LONGEST], length: 0 };

    /// None is that it has no room for all of it.
    pub fn new(text: &str) -> Option<Self> {
        Some(Self::cut(text)).filter(|word| word.as_str() == text)
    }

    /// As much of it as there is room for, in whole letters.
    pub fn cut(text: &str) -> Self {
        let length = text.floor_char_boundary(Self::LONGEST);
        let mut word = Self { length: length as u8, ..Self::EMPTY };
        word.bytes[..length].copy_from_slice(&text.as_bytes()[..length]);
        word
    }

    pub fn as_str(&self) -> &str {
        // It was cut between two letters, so this is always a text.
        str::from_utf8(&self.bytes[..usize::from(self.length)]).unwrap_or_default()
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}

impl fmt::Debug for Word {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), to)
    }
}
