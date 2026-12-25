// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// A text of a program, kept after its message is gone. A longer one is cut between two letters.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Words<const MOST: usize> {
    bytes: [u8; MOST],
    length: usize,
}

impl<const MOST: usize> Words<MOST> {
    pub const EMPTY: Self = Self { bytes: [0; MOST], length: 0 };

    /// Keeps the end, which is where a path has its name.
    pub fn end_of(text: &str) -> Self {
        let mut from = text.len().saturating_sub(MOST);
        while !text.is_char_boundary(from) {
            from += 1;
        }
        let kept = &text.as_bytes()[from..];
        let mut words = Self::EMPTY;
        words.bytes[..kept.len()].copy_from_slice(kept);
        words.length = kept.len();
        words
    }

    pub fn as_str(&self) -> &str {
        // It was cut out of a text, between two letters.
        core::str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}

impl<const MOST: usize> fmt::Debug for Words<MOST> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(formatter)
    }
}
