// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::oxi::ActorWay;

use crate::words::Words;

/// What a program calls itself. Nothing proves it.
pub type Program = Words<32>;

/// What only a paired program has. It is random, and comes from the hardware.
pub type Token = [u8; 16];

/// How many programs can be paired. The person removes one to make room.
pub const MOST_PAIRINGS: usize = 8;

/// A program that the person accepted on the device. It goes in the internal memory, and never on the card: whoever reads
/// the token can do all that the person can.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pairing {
    pub program: Program,
    pub token: Token,
}

/// Who acts on the device from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Who {
    pub way: ActorWay,
    /// Empty for one that never said what it is.
    pub program: Program,
}

/// A place in [`Pairings`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Paired(usize);

pub(crate) struct Pairings {
    list: [Option<Pairing>; MOST_PAIRINGS],
    /// Which ones the person stopped. It outlives the session, or it would be enough to connect again.
    held: [bool; MOST_PAIRINGS],
}

impl Pairings {
    pub fn new(list: [Option<Pairing>; MOST_PAIRINGS]) -> Self {
        Self { list, held: [false; MOST_PAIRINGS] }
    }

    pub const fn list(&self) -> &[Option<Pairing>; MOST_PAIRINGS] {
        &self.list
    }

    pub fn find(&self, token: &[u8]) -> Option<Paired> {
        self.list.iter().position(|pairing| pairing.is_some_and(|pairing| is_same(&pairing.token, token))).map(Paired)
    }

    pub fn get(&self, paired: Paired) -> Option<Pairing> {
        self.list[paired.0]
    }

    /// Where a program with this name goes: in its old place, as it lost its token, or in a free one.
    fn place_for(&self, program: &Program) -> Option<usize> {
        let is_its_own = |pairing: &Option<Pairing>| pairing.is_some_and(|pairing| pairing.program == *program);
        self.list.iter().position(is_its_own).or_else(|| self.list.iter().position(Option::is_none))
    }

    pub fn has_room_for(&self, program: &Program) -> bool {
        self.place_for(program).is_some()
    }

    pub fn add(&mut self, pairing: Pairing) -> Option<Paired> {
        let place = self.place_for(&pairing.program)?;
        self.list[place] = Some(pairing);
        self.held[place] = false;
        Some(Paired(place))
    }

    pub fn remove(&mut self, program: &Program) -> Option<Paired> {
        let is_it = |pairing: &Option<Pairing>| pairing.is_some_and(|pairing| pairing.program == *program);
        let place = self.list.iter().position(is_it)?;
        self.list[place] = None;
        Some(Paired(place))
    }

    pub fn hold(&mut self, paired: Paired) {
        self.held[paired.0] = true;
    }

    pub fn is_held(&self, paired: Paired) -> bool {
        self.held[paired.0]
    }

    pub fn let_all_go_on(&mut self) {
        self.held = [false; MOST_PAIRINGS];
    }
}

/// It takes as long for a token that is almost right as for any other, so nobody finds one byte by byte.
fn is_same(token: &Token, other: &[u8]) -> bool {
    token.len() == other.len() && token.iter().zip(other).fold(0, |differs, (own, other)| differs | (own ^ other)) == 0
}
