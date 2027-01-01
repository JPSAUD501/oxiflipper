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
        let _ = line.writes().write_fmt(text);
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

    pub fn push(&mut self, text: &str) {
        self.writes().text(text);
    }

    pub fn as_str(&self) -> &str {
        letters(&self.bytes, self.length)
    }

    /// For one that is put together from several things.
    pub fn writes(&mut self) -> Writes<'_> {
        Writes { bytes: &mut self.bytes, length: &mut self.length }
    }
}

/// Writes on at the end of a text of any size, so that what fills one is there once, and not again for each size. It does
/// without what `core` has for that, which takes more of the flash than all that is said with this.
pub struct Writes<'t> {
    bytes: &'t mut [u8],
    length: &'t mut usize,
}

impl Writes<'_> {
    pub fn text(&mut self, text: &str) -> &mut Self {
        let room = self.bytes.get_mut(*self.length..).unwrap_or_default();
        let fits = text.floor_char_boundary(room.len());
        room.iter_mut().zip(text.as_bytes().iter().take(fits)).for_each(|(to, byte)| *to = *byte);
        *self.length += fits;
        self
    }

    pub fn number(&mut self, number: u32) -> &mut Self {
        self.digits(number, 10, 1)
    }

    /// With its eight digits.
    pub fn hex(&mut self, number: u32) -> &mut Self {
        self.digits(number, 16, 8)
    }

    /// The same for each of these, after a space.
    pub fn all_hex(&mut self, numbers: &[u32]) -> &mut Self {
        for number in numbers {
            self.text(" ").hex(*number);
        }
        self
    }

    /// With zeros before it, until it has so many.
    #[inline(never)]
    pub fn digits(&mut self, mut number: u32, base: u32, least: usize) -> &mut Self {
        let mut digits = [b'0'; 10];
        let mut first = digits.len();
        while number > 0 {
            first -= 1;
            let digit = (number % base) as u8;
            digits[first] = digit + if digit < 10 { b'0' } else { b'a' - 10 };
            number /= base;
        }
        self.text(letters(&digits[first.min(digits.len() - least)..], least.max(digits.len() - first)))
    }
}

impl fmt::Write for Writes<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.text(text);
        Ok(())
    }
}

/// These bytes up to the first one that is no letter.
pub(crate) fn letters(bytes: &[u8], length: usize) -> &str {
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
        self.writes().write_fmt(text)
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
