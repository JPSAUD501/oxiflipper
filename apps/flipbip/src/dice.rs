// SPDX-License-Identifier: GPL-3.0-only

//! Chance for a new phrase, from a die that the person rolls. The random numbers that an app gets are for games: who
//! knows how they began knows all of them, and would have the wallet. With a die nobody has to believe in the device
//! either, because anybody can do the same on paper: the phrase is the start of the SHA-256 of the rolls, written one
//! after the other.

use oxiflipper_hash::sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::phrase::{Phrase, Size};

const MOST: usize = 100;
pub const FACES: u8 = 6;

#[derive(Clone)]
pub struct Rolls {
    /// As digits, from "1" to "6".
    faces: [u8; MOST],
    count: usize,
    size: Size,
}

/// One face came up more often than any die would do it, so somebody did not roll.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unfair;

impl Rolls {
    pub const fn new(size: Size) -> Self {
        Self { faces: [0; MOST], count: 0, size }
    }

    pub const fn size(&self) -> Size {
        self.size
    }

    /// A roll has 2.58 bits, so these have at least as many as the phrase: 129, 193 and 258.
    pub const fn needed(&self) -> usize {
        match self.size {
            Size::Twelve => 50,
            Size::Eighteen => 75,
            Size::TwentyFour => 100,
        }
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub const fn is_done(&self) -> bool {
        self.count == self.needed()
    }

    pub fn add(&mut self, face: u8) {
        if !self.is_done() {
            self.faces[self.count] = b'0' + face;
            self.count += 1;
        }
    }

    pub fn take_back(&mut self) {
        self.count = self.count.saturating_sub(1);
    }

    /// The last few of them, the newest at the end.
    pub fn last(&self) -> &str {
        str::from_utf8(&self.faces[self.count.saturating_sub(4)..self.count]).unwrap_or_default()
    }

    /// None until all of them are there.
    pub fn phrase(&self) -> Option<Result<Phrase, Unfair>> {
        let faces = self.is_done().then(|| &self.faces[..self.count])?;
        let is_much = |face: u8| 2 * faces.iter().filter(|other| **other == b'0' + face).count() > faces.len();
        if (1..=FACES).any(is_much) {
            return Some(Err(Unfair));
        }
        let hash = Zeroizing::new(sha256(&[faces]));
        Phrase::of_entropy(&hash[..self.size.entropy()]).map(Ok)
    }
}

impl Drop for Rolls {
    fn drop(&mut self) {
        self.faces.zeroize();
    }
}
