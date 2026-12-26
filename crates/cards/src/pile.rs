// SPDX-License-Identifier: GPL-3.0-only

use core::{
    fmt::{self, Write},
    ops::Deref,
};

use oxiflipper_files::{Error, Fault, Items, Value};

use crate::{Card, Rank, Suit};

/// Cards on top of each other, or side by side in a hand. The last one is on top. It has room for this many, and reads
/// as a slice of them.
#[derive(Clone, Copy, Debug)]
pub struct Pile<const ROOM: usize> {
    /// What is after `count` says nothing.
    cards: [Card; ROOM],
    count: usize,
}

impl<const ROOM: usize> Pile<ROOM> {
    pub const EMPTY: Self = Self { cards: [Card::new(Rank::Ace, Suit::Spades); ROOM], count: 0 };

    /// Says whether there was room for it. A game picks a `ROOM` that is enough for all that its rules can bring.
    pub fn push(&mut self, card: Card) -> bool {
        let Some(place) = self.cards.get_mut(self.count) else { return false };
        (*place, self.count) = (card, self.count + 1);
        true
    }

    pub fn pop(&mut self) -> Option<Card> {
        let card = self.last().copied()?;
        self.count -= 1;
        Some(card)
    }

    /// Takes the one in this place, and the ones over it move down.
    pub fn remove(&mut self, at: usize) -> Option<Card> {
        let card = self.get(at).copied()?;
        self.cards.copy_within(at + 1..self.count, at);
        self.count -= 1;
        Some(card)
    }

    /// Moves the last `count` cards over there, in the order in which they are, or none when there is no room.
    pub fn give<const OTHER: usize>(&mut self, count: usize, to: &mut Pile<OTHER>) -> bool {
        let from = self.count - count.min(self.count);
        let given = &self.cards[from..self.count];
        let Some(room) = to.cards.get_mut(to.count..to.count + given.len()) else { return false };
        room.copy_from_slice(given);
        to.count += given.len();
        self.count = from;
        true
    }

    /// Adds the cards of a line in a file. A long line comes in parts, each with some of them.
    pub fn read(&mut self, value: Value<'_>) -> Result<(), Error> {
        for word in value.words() {
            let card = word?.parse().map_err(|_| value.error(Fault::NotNumber))?;
            if !self.push(card) {
                return Err(value.error(Fault::TooMany));
            }
        }
        Ok(())
    }
}

impl<const ROOM: usize> Deref for Pile<ROOM> {
    type Target = [Card];

    fn deref(&self) -> &[Card] {
        &self.cards[..self.count]
    }
}

impl<const ROOM: usize> Items for Pile<ROOM> {
    fn count(&self) -> usize {
        self.count
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        self.get(at).map_or(Ok(()), |card| write!(out, "{card}"))
    }
}

/// A line with just this card.
impl Items for Card {
    fn count(&self) -> usize {
        1
    }

    fn write(&self, _at: usize, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{self}")
    }
}
