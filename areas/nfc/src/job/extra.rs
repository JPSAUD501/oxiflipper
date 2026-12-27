// SPDX-License-Identifier: GPL-3.0-only

//! The files of the two cards that say more than Momentum asks them for. Each is the file of the plain card, with lines of
//! our own at the end. Momentum reads the lines that it knows and leaves the rest, so it opens them as the plain card.

use core::iter;

use oxiflipper_known_cards::{Currency, Money, calypso};
use oxiflipper_files::{Data, Error, Fault, Line, Part};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::b;
use oxiflipper_nfc::blocks::{self, CardA, CardB};
use oxiflipper_nfc::file::{Head, Load, Stored};

use crate::held::Dump;

const BALANCE: &str = "Oxiflipper T-money balance";

pub(super) struct TMoney<'a>(pub &'a CardA, pub Money);

impl Stored for TMoney<'_> {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        self.0.protocol()
    }

    fn uid(&self) -> &[u8] {
        self.0.uid()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.0.part().chain(iter::once(Line::Field(BALANCE, Data::Signed(self.1.amount))))
    }
}

/// Its own lines are those that Metroflip has for them.
pub(super) struct Calypso<'a>(pub &'a CardB, pub &'a calypso::Memory);

impl Stored for Calypso<'_> {
    type Key = calypso::Key;

    fn protocol(&self) -> Protocol {
        self.0.protocol()
    }

    fn uid(&self) -> &[u8] {
        self.0.uid()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.0.0.lines().chain(calypso::records(self.1))
    }
}

/// A card of type A that takes messages, and what it said besides.
#[derive(Default)]
pub(super) struct LoadingA {
    card: blocks::Loading,
    balance: Option<i32>,
}

impl LoadingA {
    pub fn dump(self) -> Dump {
        match (self.card.card(), self.balance) {
            (Some(card), Some(amount)) => Dump::TMoney { card, balance: Money { amount, currency: Currency::Won } },
            (Some(card), None) => Dump::Blocks(card),
            (None, _) => Dump::Nothing,
        }
    }
}

impl Load for LoadingA {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        self.balance = None;
        self.card.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        match part.field {
            Some(field) if field.key == BALANCE => {
                self.balance = Some(field.value.numbers().one()?);
                Ok(true)
            }
            _ => self.card.read(part),
        }
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.card.finish()
    }
}

/// The same for type B.
#[derive(Default)]
pub(super) struct LoadingB {
    card: b::Loading,
    records: calypso::Loading,
}

impl LoadingB {
    pub fn dump(self) -> Dump {
        match (self.card.identity().map(CardB), self.records.finish()) {
            (Some(card), Ok(memory)) => Dump::Calypso { card, memory },
            // Without them it is still the card that Momentum knows.
            (Some(card), Err(_)) => Dump::BlocksB(card),
            (None, _) => Dump::Nothing,
        }
    }
}

impl Load for LoadingB {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        self.records = calypso::Loading::default();
        self.card.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        Ok(self.card.read(part)? || self.records.read(part)?)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.card.finish()
    }
}
