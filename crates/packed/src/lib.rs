// SPDX-License-Identifier: GPL-3.0-only

//! Tables that are written as rows and lie in the flash as one text.
//!
//! A `&str` in a table takes 8 bytes before its letters, only to say where they are and how many, and a row with a few of
//! them is mostly that. Here a row is its numbers and its texts, one after the other, and a text has its length before it,
//! which is one byte. The source stays a list that the compiler checks, and [`packed!`] makes the text of it, so nobody
//! writes one by hand. Whoever reads it goes from row to row, which is as quick as the lists here are short.
//!
//! ```
//! use oxiflipper_packed::{Pack, Rows, packed};
//!
//! struct Animal {
//!     name: &'static str,
//!     legs: u32,
//! }
//!
//! const fn write<const ROOM: usize>(animal: &Animal, to: &mut Pack<ROOM>) {
//!     to.text(animal.name);
//!     to.count(animal.legs);
//! }
//!
//! const ANIMALS: Rows = packed!(write, [Animal { name: "ant", legs: 6 }, Animal { name: "fish", legs: 0 }]);
//!
//! fn legs(name: &str) -> Option<u32> {
//!     let mut rows = ANIMALS;
//!     while !rows.is_over() {
//!         let (found, legs) = (rows.text(), rows.count());
//!         if found == name {
//!             return Some(legs);
//!         }
//!     }
//!     None
//! }
//!
//! assert_eq!((legs("fish"), legs("bird")), (Some(0), None));
//! ```
//!
//! What is only a list of names is [`Names`], which [`names!`] makes. What a person reads is [`Texts`], which [`texts!`]
//! makes: each takes half of its letters, and is read into a [`Room`] to be shown.

#![no_std]
#![forbid(unsafe_code)]

mod names;
mod pairs;

pub use names::Names;
pub use pairs::{Letters, Pairs, Room, Texts};
#[doc(hidden)]
pub use pairs::{Packing, Ranks, count};

/// How many bits of a number are in a byte. With the one that says that more of it comes, every byte is a letter of ASCII,
/// so that all of a table is a text and nobody has to look at its letters again.
const BITS: u32 = 6;
const MORE: u8 = 1 << BITS;

/// Where a table is written, when the program compiles: see [`packed!`]. What has no room is only counted, so the first
/// time it has none at all.
pub struct Pack<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
}

impl<const ROOM: usize> Pack<ROOM> {
    pub const EMPTY: Self = Self { bytes: [0; ROOM], length: 0 };

    /// A number that is never under 0. Up to 63 it takes one byte, and up to 4095 two.
    pub const fn count(&mut self, count: u32) {
        let mut left = count;
        while left >= 1 << BITS {
            self.put(left as u8 & (MORE - 1) | MORE);
            left >>= BITS;
        }
        self.put(left as u8);
    }

    /// Any number. From -32 to 31 it takes one byte.
    pub const fn number(&mut self, number: i32) {
        // The sign is the last bit, so that a small one is short on both sides of 0.
        self.count((number << 1 ^ number >> 31).cast_unsigned());
    }

    pub const fn text(&mut self, text: &str) {
        self.count(text.len() as u32);
        let mut at = 0;
        while at < text.len() {
            self.put(text.as_bytes()[at]);
            at += 1;
        }
    }

    /// Rows of their own in the place of one thing of a row.
    pub const fn rows(&mut self, rows: Rows) {
        self.text(rows.0);
    }

    const fn put(&mut self, byte: u8) {
        if self.length < ROOM {
            self.bytes[self.length] = byte;
        }
        self.length += 1;
    }

    #[doc(hidden)]
    pub const fn length(&self) -> usize {
        self.length
    }

    #[doc(hidden)]
    pub const fn whole(self) -> [u8; ROOM] {
        assert!(self.length == ROOM, "it is not as long as the first time");
        self.bytes
    }
}

/// What is left to read of a table. Everything is read in the order in which it was written, and a copy goes on from where
/// it was made. After the end there are only zeros and empty texts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rows(&'static str);

impl Rows {
    pub const NONE: Self = Self("");

    #[doc(hidden)]
    pub const fn of(bytes: &'static [u8]) -> Self {
        match str::from_utf8(bytes) {
            Ok(text) => Self(text),
            Err(_) => panic!("it is no text"),
        }
    }

    /// How many bytes are left.
    pub const fn left(&self) -> usize {
        self.0.len()
    }

    /// Without so many bytes, for whoever knows where a row begins.
    pub const fn from(mut self, start: usize) -> Self {
        self.take(start);
        self
    }

    pub const fn is_over(&self) -> bool {
        self.0.is_empty()
    }

    /// See [`Pack::count`].
    #[inline(never)]
    pub const fn count(&mut self) -> u32 {
        let (mut count, mut bits) = (0, 0);
        while let [byte, ..] = *self.0.as_bytes() {
            self.take(1);
            count |= ((byte & (MORE - 1)) as u32) << bits;
            bits += BITS;
            if byte & MORE == 0 || bits >= u32::BITS {
                break;
            }
        }
        count
    }

    /// See [`Pack::number`].
    pub const fn number(&mut self) -> i32 {
        let count = self.count();
        (count >> 1).cast_signed() ^ -((count & 1).cast_signed())
    }

    /// See [`Pack::text`].
    #[inline(never)]
    pub const fn text(&mut self) -> &'static str {
        let length = self.count() as usize;
        self.take(length)
    }

    /// See [`Pack::rows`].
    pub const fn rows(&mut self) -> Rows {
        Self(self.text())
    }

    const fn take(&mut self, length: usize) -> &'static str {
        let (taken, left) = match self.0.split_at_checked(length) {
            Some(both) => both,
            None => ("", ""),
        };
        self.0 = left;
        taken
    }
}

/// Makes the [`Rows`] of a list. The first is a `const fn` that writes one of them: what it writes is what has to be read,
/// in the same order. The list is a constant, and nothing of it is in the program.
#[macro_export]
macro_rules! packed {
    ($write:path, $list:expr) => {
        const {
            const fn all<const ROOM: usize>() -> $crate::Pack<ROOM> {
                let (list, mut to, mut at) = (&$list, $crate::Pack::EMPTY, 0);
                while at < list.len() {
                    $write(&list[at], &mut to);
                    at += 1;
                }
                to
            }
            const LENGTH: usize = all::<0>().length();
            const BYTES: [u8; LENGTH] = all().whole();
            $crate::Rows::of(&BYTES)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{Pack, Rows};

    #[test]
    fn what_was_written_is_read_again() {
        const NUMBERS: [i32; 9] = [0, 31, -32, 32, -33, 4_095, i32::MAX, i32::MIN, -1];
        const LONG: &str = match str::from_utf8(&[b'a'; 5_000]) {
            Ok(text) => text,
            Err(_) => panic!(),
        };
        const fn write<const ROOM: usize>(number: &i32, to: &mut Pack<ROOM>) {
            to.number(*number);
            to.text(if *number == 31 { LONG } else { "Não, é só isso" });
            to.count(number.cast_unsigned());
        }
        let mut rows = packed!(write, NUMBERS);
        for number in NUMBERS {
            assert_eq!(rows.number(), number);
            assert_eq!(rows.text(), if number == 31 { LONG } else { "Não, é só isso" });
            assert_eq!(rows.count(), number.cast_unsigned());
        }
        assert!(rows.is_over());
        assert_eq!((rows.count(), rows.text()), (0, ""));
    }

    #[test]
    fn what_was_cut_off_is_empty() {
        let mut rows = Rows("\x05abc");
        assert_eq!((rows.text(), rows.is_over()), ("", true));
    }
}
