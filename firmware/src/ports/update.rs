// SPDX-License-Identifier: GPL-3.0-only

//! Updates from the card. What speaks against a package, and how one gets to the updater, is in `crates/packages`. Here is
//! what that needs of this device, with the memory to unpack an archive, which is only lent while a package is read.
//!
//! Nothing here writes to the flash. The updater does that, after the device ended as it always does.

use oxiflipper_modules::Needed;
use oxiflipper_packages::{Last, Own, Ports, Settings, told, untold};
use oxiflipper_ports::{Card, Missed, PlainFiles};
use oxiflipper_rescue::{Journal, Page, Torn};
use oxiflipper_update::Workspace;

use super::{battery, clock::Ticking, machine::Machine, store::Store};
use crate::{arena::Arena, errand::errand, flash, kept::Kept};

/// As the [`Machine`], it is for one job at a time.
pub struct Updates {
    machine: &'static Machine,
    own: Own<'static>,
    arena: &'static Arena,
    /// What this firmware loads from the card, as its image lists it.
    needed: Needed,
}

impl Updates {
    pub const fn new(machine: &'static Machine, own: Own<'static>, arena: &'static Arena, needed: Needed) -> Self {
        Self { machine, own, arena, needed }
    }

    /// For what `crates/packages` does without the memory, such as finding the packages.
    pub fn ports<'p>(&self, card: &'p dyn Card) -> Ports<'p> {
        Ports {
            card,
            clock: &Ticking,
            battery: &battery::Kept,
            machine: self.machine,
            needed: self.needed,
            own: self.own,
        }
    }

    /// The 37 KB to read a package or a copy of the settings. None while something else has the memory.
    pub fn space(&self) -> Option<Kept<Workspace>> {
        Kept::new(self.arena, || const { Workspace::new() })
    }

    /// How the last update ended, when nobody told the person yet, and whether the store lost something of theirs.
    pub async fn untold(&self, card: &dyn Card, store: &Store) -> Result<Option<Last>, Missed> {
        let read = |page: Page, from: usize, into: &mut [u8]| flash::look(page, from, into).map_err(|_| Torn);
        let settings = if store.has_lost() { Settings::Lost } else { Settings::Kept };
        let journal = Journal::read_with(read);
        let chip = self.ports(card).machine.chip();
        errand(|here| untold(PlainFiles::new(card, here), chip, journal.state(), settings)).await
    }

    /// The person knows it now.
    pub async fn told(&self, card: &dyn Card) -> Result<(), Missed> {
        errand(|here| told(PlainFiles::new(card, here))).await
    }
}
