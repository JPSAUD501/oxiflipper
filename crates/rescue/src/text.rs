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

    /// A line as the files of a Flipper have it. The end of a line inside of the value becomes a space, so that no name
    /// can write a line of its own.
    pub fn field(&mut self, key: &str, value: &[&str]) -> Option<()> {
        field(&mut self.bytes, &mut self.length, key, value)
    }

    pub fn push(&mut self, part: &str) -> Option<()> {
        push(&mut self.bytes, &mut self.length, part)
    }
}

// Apart, so that a program has them once for texts of all sizes.

fn push(bytes: &mut [u8], length: &mut usize, part: &str) -> Option<()> {
    bytes.get_mut(*length..*length + part.len())?.copy_from_slice(part.as_bytes());
    *length += part.len();
    Some(())
}

fn field(bytes: &mut [u8], length: &mut usize, key: &str, value: &[&str]) -> Option<()> {
    push(bytes, length, key)?;
    push(bytes, length, ": ")?;
    for part in value {
        for (at, line) in part.split(['\n', '\r']).enumerate() {
            push(bytes, length, if at > 0 { " " } else { "" })?;
            push(bytes, length, line)?;
        }
    }
    push(bytes, length, "\n")
}

/// A number in digits. What the language has for that would take more than a kilobyte of the updater.
#[derive(Clone, Copy)]
pub struct Digits([u8; 10], usize);

impl Digits {
    pub const fn of(mut number: u32) -> Self {
        let (mut digits, mut start) = ([b'0'; 10], 10);
        loop {
            start -= 1;
            digits[start] = b'0' + (number % 10) as u8;
            number /= 10;
            if number == 0 {
                return Self(digits, start);
            }
        }
    }
}

impl Deref for Digits {
    type Target = str;

    fn deref(&self) -> &str {
        str::from_utf8(&self.0[self.1..]).unwrap_or_default()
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
