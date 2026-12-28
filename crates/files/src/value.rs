// SPDX-License-Identifier: GPL-3.0-only

use core::num::{IntErrorKind, ParseIntError};
use core::str::{self, FromStr};

use crate::{Decimal, Error, Fault};

/// What comes after the colon, or a part of it when the line is long.
///
/// What it is depends on the key, so whoever knows the key asks for it as that. A list may come in several parts, and
/// each has only whole words.
#[derive(Clone, Copy, Debug)]
pub struct Value<'a> {
    text: &'a [u8],
    line: u32,
    opens: bool,
    closes: bool,
    is_torn: bool,
}

/// The words of a value, each read as the same thing.
///
/// What is between two of them is space, a comma, or a comma and then space. Two commas have an empty word between them,
/// so a number that is missing there is an error and does not move the others.
#[derive(Clone, Debug)]
pub struct List<'a, T> {
    words: Rest<'a>,
    read: fn(&'a str) -> Result<T, Fault>,
}

/// The words of a list that nobody read yet. They are the same for a list of anything, so this is there once.
#[derive(Clone, Debug)]
struct Rest<'a> {
    text: &'a str,
    trouble: Option<Fault>,
    line: u32,
    is_whole: bool,
}

impl<'a> Rest<'a> {
    #[inline(never)]
    fn next(&mut self) -> Option<Result<&'a str, Fault>> {
        match self.trouble.take() {
            Some(fault) => Some(Err(fault)),
            None => next_word(&mut self.text).map(Ok),
        }
    }

    /// Nothing comes after what was read.
    #[inline(never)]
    fn end(&mut self) -> Result<(), Error> {
        if self.next().is_some() || !self.is_whole { Err(self.error(Fault::TooMany)) } else { Ok(()) }
    }

    const fn error(&self, fault: Fault) -> Error {
        Error { line: self.line, fault }
    }
}

/// Whether a word of a list ends with this byte, so that a long line can be cut after it.
pub(crate) fn ends_word(byte: u8) -> bool {
    byte == b',' || byte.is_ascii_whitespace()
}

impl<'a> Value<'a> {
    pub(crate) fn new(text: &'a [u8], line: u32, opens: bool, closes: bool, is_torn: bool) -> Self {
        Self { text, line, opens, closes, is_torn }
    }

    /// All of it, with the spaces that are in it.
    pub fn text(self) -> Result<&'a str, Error> {
        str::from_utf8(self.raw()?).map_err(|_| self.error(Fault::NotText))
    }

    /// The same, whether it is a text or not. It is for what takes the bytes as they are, such as a code.
    pub fn raw(self) -> Result<&'a [u8], Error> {
        if self.opens && self.closes { Ok(self.text) } else { Err(self.error(Fault::TooLong)) }
    }

    /// As much of the text as there is and can be read, for a name that is only shown.
    pub fn beginning(self) -> &'a str {
        self.text.utf8_chunks().next().map_or("", |chunk| chunk.valid())
    }

    /// Its words, read in the way of the format.
    // Without this, each place that reads a list has a copy of its own.
    #[inline(never)]
    pub fn list<T>(self, read: fn(&'a str) -> Result<T, Fault>) -> List<'a, T> {
        let (text, trouble) = match str::from_utf8(self.text) {
            _ if self.is_torn => ("", Some(Fault::TooLong)),
            Err(_) => ("", Some(Fault::NotText)),
            Ok(text) => (text, None),
        };
        let is_whole = self.opens && self.closes;
        List { words: Rest { text, trouble, line: self.line, is_whole }, read }
    }

    pub fn words(self) -> List<'a, &'a str> {
        self.list(Ok)
    }

    pub fn numbers<N: FromStr<Err = ParseIntError>>(self) -> List<'a, N> {
        self.list(|word| {
            word.parse().map_err(|error: ParseIntError| match error.kind() {
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => Fault::OutOfRange,
                _ => Fault::NotNumber,
            })
        })
    }

    /// None is `nan`, which upstream writes when it has no number, such as for the place where a signal was heard.
    pub fn decimals(self) -> List<'a, Option<Decimal>> {
        self.list(|word| if word.eq_ignore_ascii_case("nan") { Ok(None) } else { word.parse().map(Some) })
    }

    /// Bytes as the format writes them: `07 FF`.
    pub fn bytes(self) -> List<'a, u8> {
        self.list(hex_byte)
    }

    /// Numbers of up to 64 bits in hexadecimal, with no space inside: `000000000000FFFF`.
    pub fn hex(self) -> List<'a, u64> {
        self.list(|word| match u64::from_str_radix(word, 16) {
            Ok(number) if word.as_bytes()[0] != b'+' => Ok(number),
            Err(error) if *error.kind() == IntErrorKind::PosOverflow => Err(Fault::OutOfRange),
            _ => Err(Fault::NotHex),
        })
    }

    /// `true` or `false`, in any case.
    pub fn switches(self) -> List<'a, bool> {
        self.list(|word| match word {
            _ if word.eq_ignore_ascii_case("true") => Ok(true),
            _ if word.eq_ignore_ascii_case("false") => Ok(false),
            _ => Err(Fault::NotSwitch),
        })
    }

    /// The error for something that only the format can tell is wrong.
    pub fn error(self, fault: Fault) -> Error {
        Error { line: self.line, fault }
    }
}

/// The next word of a list, which goes from the text with what ends it.
fn next_word<'a>(text: &mut &'a str) -> Option<&'a str> {
    let left = text.trim_ascii_start();
    if left.is_empty() {
        return None;
    }
    let end = left.bytes().position(ends_word).unwrap_or(left.len());
    // An app would carry 3 KB of tables for the panic of `split_at`.
    let (word, rest) = left.split_at_checked(end)?;
    *text = rest.get(1..).unwrap_or_default();
    Some(word)
}

impl<T> Iterator for List<'_, T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let word = self.words.next()?;
        Some(word.and_then(self.read).map_err(|fault| self.words.error(fault)))
    }
}

impl<T: Copy + Default> List<'_, T> {
    /// The only word there is.
    pub fn one(self) -> Result<T, Error> {
        self.all().map(|[one]| one)
    }

    /// Exactly this many words.
    pub fn all<const COUNT: usize>(self) -> Result<[T; COUNT], Error> {
        let mut all = [T::default(); COUNT];
        self.fill(&mut all).map(|()| all)
    }

    // One for each type, and not for each length too, saves flash in all that read files.
    #[inline(never)]
    fn fill(mut self, all: &mut [T]) -> Result<(), Error> {
        for place in all {
            *place = self.next().ok_or(self.words.error(Fault::TooFew))??;
        }
        self.words.end()
    }
}

/// A byte as the format writes it, with both of its digits.
pub fn hex_byte(word: &str) -> Result<u8, Fault> {
    match word.as_bytes() {
        [high, low] if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() => {
            u8::from_str_radix(word, 16).map_err(|_| Fault::NotHex)
        }
        _ => Err(Fault::NotHex),
    }
}
