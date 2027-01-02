// SPDX-License-Identifier: GPL-3.0-only

//! What a text of this area is put together from. What `core` has for that brings more than a kilobyte into each part of
//! the area that comes from the card.

use oxiflipper_design::Text;

#[derive(Clone, Copy)]
pub(crate) enum Piece<'t> {
    Text(&'t str),
    Letter(char),
    /// With zeros before it, until there are so many digits.
    Decimal(u32, u8),
    Hex(u64, u8),
}

impl<'t> From<&'t str> for Piece<'t> {
    fn from(text: &'t str) -> Self {
        Self::Text(text)
    }
}

impl From<char> for Piece<'_> {
    fn from(letter: char) -> Self {
        Self::Letter(letter)
    }
}

impl<'t, const BYTES: usize> From<&'t Text<BYTES>> for Piece<'t> {
    fn from(text: &'t Text<BYTES>) -> Self {
        Self::Text(text.as_str())
    }
}

macro_rules! numbers {
    ($($Number:ty)+) => {
        $(impl From<$Number> for Piece<'_> {
            fn from(number: $Number) -> Self {
                Self::Decimal(number as u32, 1)
            }
        }

        impl From<&$Number> for Piece<'_> {
            fn from(number: &$Number) -> Self {
                Self::from(*number)
            }
        })+
    };
}

numbers! { u8 u16 u32 usize }

/// Both digits of a minute, or of a month.
pub(crate) fn two(number: impl Into<u32>) -> Piece<'static> {
    Piece::Decimal(number.into(), 2)
}

pub(crate) fn sign(number: impl Into<i16>) -> &'static str {
    if number.into() < 0 { "-" } else { "" }
}

pub(crate) fn hex(number: impl Into<u64>, least: usize) -> Piece<'static> {
    Piece::Hex(number.into(), least as u8)
}

/// As many letters of all of them as there is room for.
pub(crate) fn together<const BYTES: usize>(pieces: &[Piece<'_>]) -> Text<BYTES> {
    let mut text = Text::default();
    put(pieces, &mut |letter| text.push(letter));
    text
}

macro_rules! pieces {
    ($($piece:expr),+ $(,)?) => { &[$($crate::pieces::Piece::from($piece)),+] };
}
pub(crate) use pieces;

/// A text of these, one after the other.
macro_rules! text {
    ($($piece:expr),+ $(,)?) => { $crate::pieces::together($crate::pieces::pieces![$($piece),+]) };
}
pub(crate) use text;

/// Until one has no room.
pub(crate) fn put(pieces: &[Piece<'_>], push: &mut dyn FnMut(char) -> bool) {
    let _ = pieces.iter().all(|piece| {
        let (mut left, least, is_hex) = match *piece {
            Piece::Text(text) => return text.chars().all(&mut *push),
            Piece::Letter(letter) => return push(letter),
            Piece::Decimal(number, least) => (u64::from(number), least, false),
            Piece::Hex(number, least) => (number, least, true),
        };
        let mut digits = [0; 16];
        let mut first = digits.len();
        while first > 0 && (left > 0 || digits.len() - first < usize::from(least)) {
            first -= 1;
            let digit = if is_hex {
                let digit = left as u32 & 0xf;
                left >>= 4;
                digit
            } else {
                // It was no more than this from the start.
                let number = left as u32;
                left = u64::from(number / 10);
                number % 10
            };
            digits[first] = digit;
        }
        digits[first..].iter().all(|digit| push(char::from_digit(*digit, 16).unwrap_or('0').to_ascii_uppercase()))
    });
}
