// SPDX-License-Identifier: GPL-3.0-only

//! What the app was not told yet.

use oxiflipper_calls::Item as _;
use oxiflipper_kit::{ContactKey, Ending, News, Part, Refusal, Try, ibutton::Chip, rfid::Card, signal::Pulse};

/// How many pulses the app gets at once.
pub(crate) const TRAIN: usize = Pulse::MOST;

/// Where [`AppCards::next`](crate::AppCards::next) puts what is longer than a few bytes, because it cannot stay where the
/// next thing that happens would change it.
pub struct Room {
    pub(crate) pulses: [Pulse; TRAIN],
    pub(crate) bytes: [u8; Chip::TAKES],
    pub(crate) card: Option<Card>,
}

impl Room {
    pub const fn new() -> Self {
        Self { pulses: [Pulse::low(0); TRAIN], bytes: [0; Chip::TAKES], card: None }
    }
}

impl Default for Room {
    fn default() -> Self {
        Self::new()
    }
}

/// One of the [`News`], with nothing borrowed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Item {
    Ended(Part, Ending),
    Lost(Part, Refusal),
    Tag(Card),
    ContactKey(ContactKey),
    Gone(Part),
    Field(Option<u32>),
    Broken(Part),
    Tried(Part, Try),
    Served,
}

impl Item {
    const fn part(&self) -> Part {
        match self {
            Self::Ended(part, _) | Self::Lost(part, _) | Self::Gone(part) => *part,
            Self::Broken(part) | Self::Tried(part, _) => *part,
            Self::Tag(_) | Self::Field(_) => Part::Rfid,
            Self::ContactKey(_) | Self::Served => Part::ContactKey,
        }
    }

    /// Without it the app would wait for what never comes, so it is told under the lock too.
    pub const fn is_end(&self) -> bool {
        matches!(self, Self::Ended(..) | Self::Lost(..))
    }

    /// Only what a key began says this.
    pub const fn is_of_begun(&self) -> bool {
        matches!(self, Self::Ended(..) | Self::Tried(..) | Self::Served)
    }

    pub fn news(self, room: &mut Room) -> News<'_> {
        match self {
            Self::Ended(part, ending) => News::Ended(part, ending),
            Self::Lost(part, refusal) => News::Lost(part, refusal),
            Self::Tag(card) => News::Tag(room.card.insert(card)),
            Self::ContactKey(key) => News::ContactKey(key),
            Self::Gone(part) => News::Gone(part),
            Self::Field(frequency) => News::Field(Part::Rfid, frequency),
            Self::Broken(part) => News::Broken(part, 0),
            Self::Tried(part, how) => News::Tried(part, how),
            Self::Served => News::Served(Part::ContactKey),
        }
    }
}

/// From the oldest on. An app that is slow hears the newest ones, and what happened twice in a row it hears once.
pub(crate) struct Queue([Option<Item>; PLACES]);

/// Each of the three parts has at most two ends that wait, so there is always something else that can go.
const PLACES: usize = 8;

impl Queue {
    pub const NEW: Self = Self([None; PLACES]);

    pub fn push(&mut self, item: Item) {
        if self.0.iter().flatten().rfind(|waiting| waiting.part() == item.part()) == Some(&item) {
            return;
        }
        if self.0.iter().all(Option::is_some) {
            let oldest = self.0.iter().flatten().position(|item| !item.is_end()).unwrap_or(0);
            self.take_at(oldest);
        }
        if let Some(place) = self.0.iter_mut().find(|place| place.is_none()) {
            *place = Some(item);
        }
    }

    /// The oldest of those that may be told now.
    pub fn take(&mut self, may: impl Fn(&Item) -> bool) -> Option<Item> {
        let at = self.0.iter().position(|item| item.as_ref().is_some_and(&may))?;
        self.take_at(at)
    }

    fn take_at(&mut self, at: usize) -> Option<Item> {
        let item = self.0.get_mut(at)?.take();
        self.close();
        item
    }

    pub fn forget(&mut self, part: Part, is_over: impl Fn(&Item) -> bool) {
        for place in &mut self.0 {
            if place.as_ref().is_some_and(|item| item.part() == part && is_over(item)) {
                *place = None;
            }
        }
        self.close();
    }

    pub fn has(&self, item: &Item) -> bool {
        self.0.iter().flatten().any(|waiting| waiting == item)
    }

    /// Those that wait are at the front, in their order.
    fn close(&mut self) {
        let mut end = 0;
        for at in 0..PLACES {
            if self.0[at].is_some() {
                self.0.swap(end, at);
                end += 1;
            }
        }
    }
}
