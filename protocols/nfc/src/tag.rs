// SPDX-License-Identifier: GPL-3.0-only

use crate::{Checksum, Cycles, Frame, Reply, Told};

/// What a family of cards answers once a reader chose this one. It is the other side of a [`Dialog`](crate::Dialog).
///
/// The one for a card that only says who it is, is `()`.
pub trait Tag {
    /// A reader starts from the beginning.
    fn chosen(&mut self, reader: Chosen);

    /// How it takes the next frame.
    fn hears(&self) -> Hears {
        Hears::Commands
    }

    /// What the reader sent: [`Told::Checked`] or [`Told::Raw`]. The answer goes into an empty frame.
    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction;

    /// New random numbers, as in [`Card::stir`](crate::Card::stir).
    fn stir(&mut self, _random: u64) {}

    /// The reader's field is gone, for a card that remembers something for as long as it has one. An NTAG counts one
    /// reading for each field.
    fn field_lost(&mut self) {}
}

/// How a card that was chosen takes a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hears {
    /// With its checksum. The questions that wake a card or send it to sleep are not for the family.
    Commands,
    /// With its checksum, and as a block of ISO14443-4, whatever it is. Only a goodbye in a block ends that.
    Blocks,
    /// Just as it is, because the reader encrypts it now.
    Raw,
}

/// What the reader said about itself while it chose the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chosen {
    /// Nothing: in type A, that comes later.
    A,
    B {
        /// The longest frame that it takes.
        longest: usize,
        /// The number that it calls the card by from now on.
        number: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reaction {
    Send {
        /// Whether the checksum goes after it.
        has_checksum: bool,
        /// Whether the card sleeps after it, until a reader chooses it again.
        is_last: bool,
    },
    Silence,
    Sleep,
}

impl Reaction {
    /// An answer with a checksum, after which the card listens on.
    pub const ANSWER: Self = Self::Send { has_checksum: true, is_last: false };
}

impl Tag for () {
    fn chosen(&mut self, _: Chosen) {}

    fn told(&mut self, _: Told<'_>, _: &mut Frame) -> Reaction {
        Reaction::Silence
    }
}

/// Puts a reaction into the words of the radio.
pub(crate) fn reply(answer: &mut Frame, reaction: Reaction, checksum: Checksum, after: Cycles) -> Reply<'_> {
    match reaction {
        Reaction::Send { has_checksum, is_last } => {
            if has_checksum {
                answer.push_checksum(checksum);
            }
            match answer.is_cut() {
                true => Reply::Silence,
                false => Reply::Send { frame: answer, after, is_last },
            }
        }
        Reaction::Silence => Reply::Silence,
        Reaction::Sleep => Reply::Sleep,
    }
}
