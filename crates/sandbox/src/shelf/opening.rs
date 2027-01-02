// SPDX-License-Identifier: GPL-3.0-only

use core::{alloc::Layout, cell::Cell};

use oxiflipper_calls::Reader;
use oxiflipper_design::{Fact, Line, Text};
use oxiflipper_kit::Rights;
use oxiflipper_ports::{
    Card,
    mods::{Refusal, Trouble},
};

use super::{
    counter::{Counter, Item},
    ready::Ready,
};
use crate::{files::Home, package::Allowed};

/// A mod that the person allowed, and that opens now, or only says what is on a card.
pub struct Opening<'a> {
    pub(super) card: &'a dyn Card,
    pub(super) ready: &'a Ready,
    pub(super) file: Option<&'a str>,
    /// Who wants to know what it says.
    pub(super) asks: Option<&'a Counter>,
    pub(super) has_told: Cell<bool>,
}

impl<'a> Opening<'a> {
    /// What the person allowed, from which its key is made.
    pub fn allowed(&self) -> Allowed {
        self.ready.allowed
    }

    /// What the person opened it with, from `/ext` on.
    pub fn file(&self) -> Option<&'a str> {
        self.file
    }

    /// The card of 13.56 MHz in which file it is asked about, with [`Guest::explain`](crate::Guest::explain), and what it
    /// says goes to [`tell`](Self::tell). It does not open then, and nobody sees it.
    pub fn explains(&self) -> Option<&'a str> {
        self.file.filter(|_| self.asks.is_some())
    }

    /// What it takes while it is open.
    pub fn memory(&self) -> Layout {
        self.ready.memory
    }

    /// Which one it is, for the log.
    pub fn id(&self) -> &'a str {
        self.ready.id.as_str()
    }

    /// What the person allowed it.
    pub fn rights(&self) -> Rights {
        self.allowed().rights()
    }

    /// Its files, those that came with it, and the rest of the card as far as the person allowed it.
    pub fn home(&self) -> Result<Home<'a>, Trouble> {
        let Ready { folder, path, shelf, .. } = self.ready;
        let home = Home::new(self.card, folder.as_str(), self.rights(), self.file);
        let home = home.and_then(|home| match shelf {
            Some(shelf) => home.with_shipped(path.as_str(), shelf.clone()),
            None => Some(home),
        });
        home.ok_or(Trouble::Refused(Refusal::Damaged))
    }

    /// Passes on what it says about the card, as [`Guest::explain`](crate::Guest::explain) gave it.
    pub async fn tell(&self, facts: &[u8]) {
        let Some(counter) = self.asks else { return };
        let mut from = Reader::new(facts);
        while let Ok(fact) = from.take::<Fact<'_>>() {
            self.has_told.set(true);
            counter.offer(Item::Fact { name: Text::of(fact.name), value: Line::of(fact.value) }).await;
        }
    }
}
