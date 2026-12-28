// SPDX-License-Identifier: GPL-3.0-only

//! What an update needs of this device, with the memory to unpack an archive, which is only lent while a package is read.
//! What speaks against a package, and how one gets to the updater, is in `crates/packages`.
//!
//! Nothing here writes to the flash. The updater does that, after the device ended as it always does.

use oxiflipper_modules::Listed;
use oxiflipper_packages::{OnCard, Own, Ports, Settings, settle};
use oxiflipper_ports::Card;
use oxiflipper_storage::Error;
use oxiflipper_update::Workspace;

use super::{battery, clock::Ticking, machine::Machine, store::Store};
use crate::{arena::Arena, kept::Kept};

/// As the [`Machine`], it is for one job at a time.
pub struct Updates {
    pub machine: &'static Machine,
    pub arena: &'static Arena,
    /// The parts of this firmware that are on the card, as its image lists them. There is none while all of it is in the
    /// flash.
    pub parts: &'static [Listed],
    pub own: Own<'static>,
}

impl Updates {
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
}

/// Writes down what the updater could not know of the last update. Whoever hears of the card calls it once in each start,
/// when the card is ready and before `Shell::welcome`, whose screen looks at once for what there is to tell. A welcome
/// without a card finds nothing to tell, and does not look again.
pub async fn look_back(card: &dyn Card, store: &Store) -> Result<(), Error> {
    let settings = if store.has_lost() { Settings::Lost } else { Settings::Kept };
    settle(&mut OnCard::new(card, None), settings).await
}
