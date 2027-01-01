// SPDX-License-Identifier: GPL-3.0-only

//! Updates from the card. What speaks against a package, and how one gets to the updater, is in `crates/packages`. Here is
//! what that needs of this device, with the memory to unpack an archive, which is only lent while a package is read.
//!
//! Nothing here writes to the flash. The updater does that, after the device ended as it always does.

use oxiflipper_modules::Listed;
use oxiflipper_packages::{
    Last, OnCard, Own, Place, Ports, Settings, Stayed, Weighed, Yes, hand_over, told, untold, weigh,
};
use oxiflipper_ports::Card;
use oxiflipper_rescue::{Journal, Page, Torn};
use oxiflipper_storage::Error;
use oxiflipper_update::Workspace;

use super::{battery, clock::Ticking, machine::Machine, store::Store};
use crate::{arena::Arena, flash, kept::Kept};

/// As the [`Machine`], it is for one job at a time.
pub struct Updates {
    machine: &'static Machine,
    own: Own<'static>,
    arena: &'static Arena,
    /// The parts of this firmware that are on the card, as its image lists them. There is none while all of it is in the
    /// flash.
    parts: &'static [Listed],
}

/// Why nobody knows whether a package is good.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unweighed {
    /// The card is not read any more, or there is no package.
    Card(Error),
    /// Something else has the 37 KB that this needs.
    NoMemory,
}

impl Updates {
    pub const fn new(
        machine: &'static Machine,
        own: Own<'static>,
        arena: &'static Arena,
        parts: &'static [Listed],
    ) -> Self {
        Self { machine, own, arena, parts }
    }

    /// For what `crates/packages` does without the memory, such as finding the packages.
    pub fn ports<'p>(&self, card: &'p dyn Card) -> Ports<'p> {
        Ports {
            card,
            clock: &Ticking,
            battery: &battery::Kept,
            machine: self.machine,
            parts: self.parts,
            own: self.own,
        }
    }

    /// The 37 KB to read a package or a copy of the settings. None while something else has the memory.
    pub fn space(&self) -> Option<Kept<Workspace>> {
        Kept::new(self.arena, || const { Workspace::new() })
    }

    /// Reads all of a package, and writes nothing. It tells how many kilobytes it read, and of how many.
    pub async fn weigh(&self, card: &dyn Card, place: &Place, tell: &dyn Fn(u32, u32)) -> Result<Weighed, Unweighed> {
        let mut work = self.space().ok_or(Unweighed::NoMemory)?;
        weigh(&mut OnCard::new(card, Some(tell)), self.ports(card), place, &mut work).await.map_err(Unweighed::Card)
    }

    /// Leaves the word for the updater, ends the device and starts it. It only comes back when that did not begin.
    pub async fn hand_over(&self, card: &dyn Card, weighed: &Weighed, yes: Yes<'_>) -> Stayed {
        hand_over(self.ports(card), weighed, yes).await
    }

    /// How the last update ended, when nobody told the person yet, and whether the store lost something of theirs.
    pub async fn untold(&self, card: &dyn Card, store: &Store) -> Result<Option<Last>, Error> {
        let read = |page: Page, from: usize, into: &mut [u8]| flash::look(page, from, into).map_err(|_| Torn);
        let settings = if store.has_lost() { Settings::Lost } else { Settings::Kept };
        let journal = Journal::read_with(read);
        untold(&mut OnCard::new(card, None), self.ports(card).machine.chip(), journal.state(), settings).await
    }

    /// The person knows it now.
    pub async fn told(&self, card: &dyn Card) -> Result<(), Error> {
        told(&mut OnCard::new(card, None)).await
    }
}
