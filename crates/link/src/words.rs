// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// A text of a program, kept after its message is gone. A longer one is cut between two letters.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Words<const MOST: usize> {
    length: u8,
    bytes: [u8; MOST],
}

impl<const MOST: usize> Words<MOST> {
    pub const EMPTY: Self = Self { length: 0, bytes: [0; MOST] };

    /// Keeps the end, which is where a path has its name.
    pub fn end_of(text: &str) -> Self {
        let mut words = Self::EMPTY;
        words.length = keep(&mut words.bytes, text);
        words
    }

    pub fn as_str(&self) -> &str {
        read(&self.bytes, self.length)
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}

fn keep(place: &mut [u8], text: &str) -> u8 {
    let mut kept = text;
    while kept.len() > place.len() {
        let mut letters = kept.chars();
        letters.next();
        kept = letters.as_str();
    }
    for (place, byte) in place.iter_mut().zip(kept.as_bytes()) {
        *place = *byte;
    }
    kept.len() as u8
}

fn read(bytes: &[u8], length: u8) -> &str {
    // It was cut out of a text, between two letters.
    core::str::from_utf8(&bytes[..bytes.len().min(length.into())]).unwrap_or_default()
}

impl<const MOST: usize> fmt::Debug for Words<MOST> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(formatter)
    }
}
