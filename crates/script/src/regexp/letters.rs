// SPDX-License-Identifier: GPL-3.0-only

//! The letters of a text as an expression sees them: units of 16 bits, or whole letters with the flag `u`.

use crate::text::{Letters, halves, is_inside, letter_at, size_of};

/// A text whose places are bytes. The second unit of a letter that takes two is in the middle of its four bytes.
#[derive(Clone, Copy)]
pub(super) struct Source<'t> {
    pub bytes: &'t [u8],
    pub letters: Letters,
    pub by_letters: bool,
}

impl Source<'_> {
    /// The letter behind a place, and the place behind that.
    pub fn after(self, at: usize) -> Option<(u32, usize)> {
        let first = *self.bytes.get(at)?;
        if first < 0x80 || self.letters == Letters::Raw {
            return Some((first as u32, at + 1));
        }
        if is_inside(first) {
            return Some((self.half(at.saturating_sub(2), true), at + 2));
        }
        if first >= 0xf0 && !self.by_letters {
            return Some((self.half(at, false), at + 2));
        }
        Some((letter_at(self.bytes, at), at + size_of(first)))
    }

    /// The letter before a place, and the place before that.
    pub fn before(self, at: usize) -> Option<(u32, usize)> {
        let mut start = at.checked_sub(1)?;
        let last = *self.bytes.get(start)?;
        if last < 0x80 || self.letters == Letters::Raw {
            return Some((last as u32, start));
        }
        if self.is_middle(at) {
            return Some((self.half(at.saturating_sub(2), false), at.saturating_sub(2)));
        }
        while start > 0 && self.bytes.get(start).is_some_and(|byte| is_inside(*byte)) {
            start -= 1;
        }
        if self.bytes.get(start) >= Some(&0xf0) && !self.by_letters {
            return Some((self.half(start, true), start + 2));
        }
        Some((letter_at(self.bytes, start), start))
    }

    /// Whether a place is between the two units of a letter.
    pub fn is_middle(self, at: usize) -> bool {
        self.letters == Letters::Wide && self.bytes.get(at).is_some_and(|byte| is_inside(*byte))
    }

    fn half(self, start: usize, is_second: bool) -> u32 {
        let (first, second) = halves(letter_at(self.bytes, start));
        second.filter(|_| is_second).unwrap_or(first) as u32
    }
}

/// The classes that have a letter of their own: `\d`, `\s` and `\w`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Digit,
    Space,
    Word,
}

impl Kind {
    pub fn of(letter: u32) -> Option<Self> {
        Some(match u8::try_from(letter).ok()?.to_ascii_lowercase() {
            b'd' => Self::Digit,
            b's' => Self::Space,
            b'w' => Self::Word,
            _ => return None,
        })
    }

    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0 => Self::Digit,
            1 => Self::Space,
            _ => Self::Word,
        }
    }

    /// The letters in it, from the first on.
    pub fn ranges(self) -> &'static [(u16, u16)] {
        match self {
            Self::Digit => &[(0x30, 0x39)],
            Self::Space => &[
                (9, 13),
                (0x20, 0x20),
                (0xa0, 0xa0),
                (0x1680, 0x1680),
                (0x2000, 0x200a),
                (0x2028, 0x2029),
                (0x202f, 0x202f),
                (0x205f, 0x205f),
                (0x3000, 0x3000),
                (0xfeff, 0xfeff),
            ],
            Self::Word => &[(0x30, 0x39), (0x41, 0x5a), (0x5f, 0x5f), (0x61, 0x7a)],
        }
    }

    pub fn has(self, letter: u32) -> bool {
        self.ranges().iter().any(|range| (range.0 as u32..=range.1 as u32).contains(&letter))
    }
}

pub(super) fn ends_line(letter: u32) -> bool {
    matches!(letter, 10 | 13 | 0x2028 | 0x2029)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_of_two_units_is_read_from_both_sides() {
        let source = Source { bytes: "a\u{1f600}é".as_bytes(), letters: Letters::Wide, by_letters: false };
        assert_eq!(source.after(1), Some((0xd83d, 3)));
        assert_eq!(source.after(3), Some((0xde00, 5)));
        assert_eq!(source.before(5), Some((0xde00, 3)));
        assert_eq!(source.before(3), Some((0xd83d, 1)));
        assert_eq!(source.before(7), Some((0xe9, 5)));
        let whole = Source { by_letters: true, ..source };
        assert_eq!(whole.after(1), Some((0x1f600, 5)));
        assert_eq!(whole.before(5), Some((0x1f600, 1)));
    }
}
