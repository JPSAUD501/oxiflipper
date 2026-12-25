// SPDX-License-Identifier: GPL-3.0-only

//! What the dial of a padlock says about its combination, by the method of Samy Kamkar.

use oxiflipper_design::Line;

/// The numbers on the dial, from 0. The resistance is felt between two of them as well.
pub const NUMBERS: u8 = 40;
pub const HALVES: u8 = 2 * NUMBERS;

/// What is written on the dial.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dial {
    Numbers,
    /// A letter for every second number, from Y in the place of 0.
    Letters,
}

const LETTERS: &[u8; NUMBERS as usize / 2] = b"YABCDEFGHILMNOPRSTUW";

impl Dial {
    pub fn number(self, number: u8) -> Line {
        match self {
            Self::Numbers => Line::from_format(format_args!("{number}")),
            Self::Letters => {
                let half = if number.is_multiple_of(2) { "" } else { ".5" };
                Line::from_format(format_args!("{}{half}", letter(number / 2)))
            }
        }
    }

    /// `half` counts halves of a number.
    pub fn half(self, half: u8) -> Line {
        match self {
            Self::Numbers => Line::from_format(format_args!("{}.{}", half / 2, half % 2 * 5)),
            Self::Letters => Line::from_format(format_args!("{}.{:02}", letter(half / 4), half % 4 * 25)),
        }
    }
}

fn letter(at: u8) -> char {
    char::from(LETTERS[usize::from(at) % LETTERS.len()])
}

/// What was felt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lock {
    /// The two numbers that the dial catches on, each from 0 to 39.
    pub grooves: [u8; 2],
    /// Where it resists, in halves of a number, from 0 to 79.
    pub resistance: u8,
}

pub type Code = [u8; 3];

impl Lock {
    pub fn first(&self) -> u8 {
        (self.resistance.div_ceil(2) + 5) % NUMBERS
    }

    /// The numbers that lie as the first one does, seen from the grooves. A lock that was felt right has two of them.
    pub fn thirds(&self) -> impl Iterator<Item = u8> + use<> {
        let (remainder, [one, other]) = (self.first() % 4, self.grooves);
        // Two grooves that are whole tens apart lead to the same numbers.
        let is_new = one % 10 != other % 10;
        let both =
            move |turn: u8| [Some(one), is_new.then_some(other)].map(|groove| Some((groove? + 10 * turn) % NUMBERS));
        (0..4).flat_map(both).flatten().filter(move |third| third % 4 == remainder)
    }

    /// The parts of the lock do not let the second number be two away from the third one.
    pub fn seconds(&self, third: u8) -> impl Iterator<Item = u8> + use<> {
        let from = (self.first() + 2) % 4;
        let is_too_close = move |second: u8| [2, NUMBERS - 2].contains(&second.abs_diff(third));
        (0..NUMBERS / 4).map(move |at| from + 4 * at).filter(move |second| !is_too_close(*second))
    }

    /// Every code that is left, with this third number, or with each of them while nobody knows which it is.
    pub fn codes(&self, third: Option<u8>) -> impl Iterator<Item = Code> + use<> {
        let lock = *self;
        let thirds = lock.thirds().filter(move |one| third.is_none_or(|third| third == *one));
        thirds.flat_map(move |third| lock.seconds(third).map(move |second| [lock.first(), second, third]))
    }
}
