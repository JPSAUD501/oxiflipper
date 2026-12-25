// SPDX-License-Identifier: GPL-3.0-only

use crate::{Address, Trouble};

/// What a [`Search`] wants next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Reset the bus and write [`Search::COMMAND`], and call [`Search::begun`].
    Begin,
    /// Read a bit and one more. When they differ, write the first. When both are 0, some of those that are left have a 0
    /// here and some have a 1, so write `or_else`. When both are 1, nobody is left, and nothing is written. Then call
    /// [`Search::heard`].
    Bit { or_else: bool },
    /// One of them. [`Search::next`] looks for another.
    Found(Address),
    /// There are no more, and [`Search::next`] begins with the first again.
    Over,
    /// The next look begins with the first again.
    Trouble(Trouble),
}

/// Finds all chips on a 1-Wire bus, one in each round. All of them say the next bit of their address at once, and those
/// that have another one than the bit that is written back keep quiet from there on.
#[derive(Clone, Debug, Default)]
pub struct Search {
    address: [u8; 8],
    /// How many bits of this round are known.
    known: u8,
    /// The last bit where the round before went the way of the 0 although there was a 1 too, counted from 1. This round
    /// takes the 1 there.
    turn: u8,
    /// The same of this round, so far.
    next_turn: u8,
    is_over: bool,
}

impl Search {
    pub const COMMAND: u8 = 0xF0;

    /// Begins a round.
    #[expect(clippy::should_implement_trait, reason = "one round is many steps, and an iterator has only this one")]
    pub fn next(&mut self) -> Look {
        if self.is_over {
            *self = Self::default();
            return Look::Over;
        }
        self.known = 0;
        self.next_turn = 0;
        Look::Begin
    }

    /// Whether somebody answered the reset.
    pub fn begun(&mut self, is_anybody: bool) -> Look {
        if is_anybody { self.bit() } else { self.fail(Trouble::NoAnswer) }
    }

    /// The two bits.
    pub fn heard(&mut self, first: bool, second: bool) -> Look {
        let bit = match (first, second) {
            // Somebody was taken away in the middle.
            (true, true) => return self.fail(Trouble::NoAnswer),
            (false, false) => {
                let bit = self.or_else();
                if !bit {
                    self.next_turn = self.known + 1;
                }
                bit
            }
            (first, _) => first,
        };
        let (byte, mask) = self.place();
        if bit {
            self.address[byte] |= mask;
        } else {
            self.address[byte] &= !mask;
        }
        self.known += 1;
        if self.known < 64 {
            return self.bit();
        }
        self.turn = self.next_turn;
        self.is_over = self.turn == 0;
        match Address::new(self.address) {
            Some(address) => Look::Found(address),
            None => self.fail(Trouble::Damaged),
        }
    }

    fn bit(&self) -> Look {
        Look::Bit { or_else: self.or_else() }
    }

    /// Up to the turn this round goes the way of the one before, there it takes the 1, and after it the 0.
    fn or_else(&self) -> bool {
        let (byte, mask) = self.place();
        let number = self.known + 1;
        if number < self.turn { self.address[byte] & mask != 0 } else { number == self.turn }
    }

    /// Where the bit that comes next is. The lowest of a byte is the first.
    fn place(&self) -> (usize, u8) {
        let known = usize::from(self.known % 64);
        (known / 8, 1 << (known % 8))
    }

    fn fail(&mut self, trouble: Trouble) -> Look {
        *self = Self::default();
        Look::Trouble(trouble)
    }
}
