// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::oxi::ActorWay;

use crate::{WAYS, words::Words};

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

pub(crate) struct Pairings<'a> {
    list: &'a mut [Option<Pairing>; MOST_PAIRINGS],
}

impl<'a> Pairings<'a> {
    pub fn new(list: &'a mut [Option<Pairing>; MOST_PAIRINGS]) -> Self {
        Self { list }
    }

    pub const fn list(&self) -> &[Option<Pairing>; MOST_PAIRINGS] {
        self.list
    }

    pub fn find(&self, token: &[u8]) -> Option<Paired> {
        self.list.iter().position(|pairing| pairing.is_some_and(|pairing| is_same(&pairing.token, token))).map(Paired)
    }

    pub fn get(&self, paired: Paired) -> Option<Pairing> {
        self.list[paired.0]
    }

    /// In a free place, or in that of the one with this name, which has to go first.
    pub fn has_room_for(&self, program: &Program) -> bool {
        self.list.iter().any(|pairing| pairing.is_none_or(|pairing| pairing.program == *program))
    }

    pub fn add(&mut self, pairing: Pairing) -> Option<Paired> {
        let place = self.list.iter().position(Option::is_none)?;
        self.list[place] = Some(pairing);
        Some(Paired(place))
    }

    pub fn remove(&mut self, program: &Program) -> Option<Paired> {
        let is_it = |pairing: &Option<Pairing>| pairing.is_some_and(|pairing| pairing.program == *program);
        let place = self.list.iter().position(is_it)?;
        self.list[place] = None;
        Some(Paired(place))
    }
}

/// Who may not act until the person lets it go on, for each way: every pairing, and last whoever is not paired.
/// It outlives the session, or it would be enough to connect again.
pub(crate) struct Holds([[bool; MOST_PAIRINGS + 1]; WAYS]);

impl Holds {
    pub const NONE: Self = Self([[false; MOST_PAIRINGS + 1]; WAYS]);
    const STRANGERS: usize = MOST_PAIRINGS;

    pub const fn is_held(&self, way: ActorWay, paired: Option<Paired>) -> bool {
        let place = match paired {
            Some(Paired(place)) => place,
            None => Self::STRANGERS,
        };
        self.0[way as usize][place]
    }

    /// The person stopped it. One that did not say who it is can be any of those that come the same way.
    pub fn stop(&mut self, way: ActorWay, paired: Option<Paired>) {
        match paired {
            Some(paired) => self.hold(way, paired),
            None => self.0[way as usize] = [true; MOST_PAIRINGS + 1],
        }
    }

    /// Wherever it comes by, and nobody who is not paired goes on where it is, or it would be enough to say no more who it
    /// is.
    pub fn hold(&mut self, way: ActorWay, paired: Paired) {
        for held in &mut self.0 {
            held[paired.0] = true;
        }
        self.0[way as usize][Self::STRANGERS] = true;
    }

    /// The person said yes to it after all that they stopped.
    pub fn let_go_on(&mut self, paired: Paired) {
        for held in &mut self.0 {
            held[paired.0] = false;
        }
    }
}

/// It takes as long for a token that is almost right as for any other, so nobody finds one byte by byte.
fn is_same(token: &Token, other: &[u8]) -> bool {
    token.len() == other.len() && token.iter().zip(other).fold(0, |differs, (own, other)| differs | (own ^ other)) == 0
}
