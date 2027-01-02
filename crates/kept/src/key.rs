// SPDX-License-Identifier: GPL-3.0-only

use crate::part::{LONGEST, MOST, size};

/// How often a page can end in the middle of a value: so many parts more than one.
const ENDS: usize = 3;

/// The number of a value, and the most bytes that the value can have. A limit for each keeps one from taking the room of
/// the others.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    pub number: u8,
    pub is_twice: bool,
    pub limit: u16,
}

impl Key {
    /// `None` when the number is not from 1 to 30, or when no value can be as long as this.
    pub const fn new(number: u8, limit: usize) -> Option<Self> {
        if number == 0 || number as usize > MOST || limit >= LONGEST {
            return None;
        }
        Some(Self { number, is_twice: false, limit: limit as u16 })
    }

    /// Its value is written twice, one behind the other. So a single place that is damaged later never brings the one from
    /// before back, for whoever would rather have none.
    pub const fn twice(self) -> Self {
        Self { is_twice: true, ..self }
    }

    /// With its version.
    pub(crate) const fn longest(self) -> usize {
        1 + self.limit as usize
    }

    pub(crate) const fn copies(self) -> usize {
        1 + self.is_twice as usize
    }

    /// The most that this can take of [`Store::room`](crate::Store::room).
    pub const fn room(self) -> usize {
        room(self.longest()) * self.copies()
    }

    /// What all of these can take together.
    pub const fn rooms(keys: &[Self]) -> usize {
        let (mut rooms, mut at) = (0, 0);
        while at < keys.len() {
            rooms += keys[at].room();
            at += 1;
        }
        rooms
    }
}

/// What a value with so many bytes takes at most, with its version and in however many parts. Without one it is none.
pub const fn room(length: usize) -> usize {
    match length {
        0 => 0,
        1..=SMALL => size(length),
        _ => size(length) + ENDS * size(0),
    }
}

/// A part that is not the last one has as much at least, so what is no longer than this is never in two.
pub const SMALL: usize = 64;
