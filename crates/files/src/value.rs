// SPDX-License-Identifier: GPL-3.0-only

use core::num::{IntErrorKind, ParseIntError};
use core::str::{self, FromStr, SplitAsciiWhitespace};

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
#[derive(Clone, Debug)]
pub struct List<'a, T> {
    words: SplitAsciiWhitespace<'a>,
    trouble: Option<Fault>,
    line: u32,
    is_whole: bool,
    read: fn(&'a str) -> Result<T, Fault>,
}

impl<'a> Value<'a> {
    pub(crate) fn new(text: &'a [u8], line: u32, opens: bool, closes: bool, is_torn: bool) -> Self {
        Self { text, line, opens, closes, is_torn }
    }

    /// All of it, with the spaces that are in it.
    pub fn text(self) -> Result<&'a str, Error> {
        if !(self.opens && self.closes) {
            return Err(self.error(Fault::TooLong));
        }
        str::from_utf8(self.text).map_err(|_| self.error(Fault::NotText))
    }

    /// As much of the text as there is and can be read, for a name that is only shown.
    pub fn beginning(self) -> &'a str {
        self.text.utf8_chunks().next().map_or("", |chunk| chunk.valid())
    }

    /// Its words, read in the way of the format.
    pub fn list<T>(self, read: fn(&'a str) -> Result<T, Fault>) -> List<'a, T> {
        let (text, trouble) = match str::from_utf8(self.text) {
            _ if self.is_torn => ("", Some(Fault::TooLong)),
            Err(_) => ("", Some(Fault::NotText)),
            Ok(text) => (text, None),
        };
        let words = text.split_ascii_whitespace();
        List { words, trouble, line: self.line, is_whole: self.opens && self.closes, read }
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

    pub fn decimals(self) -> List<'a, Decimal> {
        self.list(str::parse)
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

impl<T> Iterator for List<'_, T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let read = match self.trouble.take() {
            Some(fault) => Err(fault),
            None => (self.read)(self.words.next()?),
        };
        Some(read.map_err(|fault| Error { line: self.line, fault }))
    }
}

impl<T: Copy + Default> List<'_, T> {
    /// The only word there is.
    pub fn one(self) -> Result<T, Error> {
        self.all().map(|[one]| one)
    }

    /// Exactly this many words.
    pub fn all<const COUNT: usize>(mut self) -> Result<[T; COUNT], Error> {
        let line = self.line;
        let mut all = [T::default(); COUNT];
        for place in &mut all {
            *place = self.next().ok_or(Error { line, fault: Fault::TooFew })??;
        }
        if self.next().is_some() || !self.is_whole {
            return Err(Error { line, fault: Fault::TooMany });
        }
        Ok(all)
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
