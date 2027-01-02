// SPDX-License-Identifier: GPL-3.0-only

//! QR codes, from a text to the dots, as in ISO/IEC 18004. It goes up to version 11, with 61 dots on a side: the next
//! one is as tall as the display, and has no clear edge left.
//!
//! The steps, and what makes one mask better than another, follow the libraries in the NOTICE beside this crate, so
//! that a text gives the same code here and in Momentum. An app that uses it adds that NOTICE to its own.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod picture;
mod words;

use draw::Sheet;
use words::Words;

pub const NOTICE: &str = include_str!("../NOTICE");

/// The largest version that is made here.
pub const LAST: u8 = 11;
/// How many dots that has on a side.
const WIDEST: usize = side(LAST);
/// How many bytes that has, with those that correct errors.
const LONGEST: usize = 404;

/// How the text is packed. Each takes more kinds of letters than the one before, and more room for each of them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Mode {
    /// Only digits.
    Numbers,
    /// Digits, capitals, a space and `$%*+-./:`.
    Capitals,
    Bytes,
}

/// How much of the code can be dirty or covered and still be read: 7%, 15%, 25% and 30%.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Low,
    Medium,
    Quartile,
    High,
}

/// The dots, without the clear edge that a reader wants around them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Code {
    /// One bit for each dot, from the left.
    rows: [u64; WIDEST],
    side: usize,
}

/// How many dots a version has on a side.
const fn side(version: u8) -> usize {
    17 + 4 * version as usize
}

const LETTERS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

impl Mode {
    pub const ALL: [Self; 3] = [Self::Numbers, Self::Capitals, Self::Bytes];

    /// The one that packs this text the best.
    pub fn of(text: &[u8]) -> Self {
        Self::ALL.into_iter().find(|mode| mode.takes(text)).unwrap_or(Self::Bytes)
    }

    pub fn takes(self, text: &[u8]) -> bool {
        match self {
            Self::Numbers => text.iter().all(u8::is_ascii_digit),
            Self::Capitals => text.iter().all(|letter| LETTERS.contains(letter)),
            Self::Bytes => true,
        }
    }

    /// How many bits say how long the text is.
    const fn count_bits(self, version: u8) -> usize {
        match (self, version) {
            (Self::Numbers, ..=9) => 10,
            (Self::Numbers, _) => 12,
            (Self::Capitals, ..=9) => 9,
            (Self::Capitals, _) => 11,
            (Self::Bytes, ..=9) => 8,
            (Self::Bytes, _) => 16,
        }
    }

    /// How many bits this many letters take.
    const fn bits(self, letters: usize) -> usize {
        match self {
            Self::Numbers => letters / 3 * 10 + [0, 4, 7][letters % 3],
            Self::Capitals => letters / 2 * 11 + letters % 2 * 6,
            Self::Bytes => letters * 8,
        }
    }
}

impl Level {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::Quartile, Self::High];

    /// Whether a text of this many bytes fits.
    pub fn fits(self, mode: Mode, version: u8, letters: usize) -> bool {
        // Longer than any code, so that counting its bits is safe.
        letters < 8 * LONGEST
            && 4 + mode.count_bits(version) + mode.bits(letters) <= 8 * words::Shape::of(version, self).data()
    }
}

impl Code {
    pub const EMPTY: Self = Self { rows: [0; _], side: 0 };

    /// None when the text does not fit, when the mode does not have its letters, or for a version that is not made
    /// here.
    pub fn new(text: &[u8], mode: Mode, version: u8, level: Level) -> Option<Self> {
        let mut code = Self::EMPTY;
        code.become_one(text, mode, version, level).then_some(code)
    }

    /// The same in the place of this one, for an app without the stack for another. False is the None there.
    pub fn become_one(&mut self, text: &[u8], mode: Mode, version: u8, level: Level) -> bool {
        let is_made_here = (1..=LAST).contains(&version) && mode.takes(text) && level.fits(mode, version, text.len());
        if is_made_here {
            Sheet::draw(self, version, level, &Words::new(text, mode, version, level));
        }
        is_made_here
    }

    /// How many dots there are on a side.
    pub const fn side(&self) -> usize {
        self.side
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.side && self.rows.get(y).is_some_and(|row| row >> x & 1 == 1)
    }
}
