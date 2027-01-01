// SPDX-License-Identifier: GPL-3.0-only

//! What only some apps need, or the list of them only now and then. It is behind this one name, so that a firmware can have
//! the code for it somewhere else than in the flash.

use core::{convert::Infallible, future::pending};

use oxiflipper_ports::mods::{Answer, Trouble};
use oxiflipper_sandbox::{Errand, Listing, Window};

use crate::{arena::Arena, kept::Kept};

pub struct Seldom {
    pub arena: &'static Arena,
}

impl Seldom {
    /// What an app has of the radios, the readers, the cable and the pins, for as long as it is open. That is nothing yet.
    /// It is polled before the app runs.
    pub async fn serve(&self, _name: &str, _window: &Window) -> Infallible {
        pending().await
    }

    pub async fn list(&self, listing: Listing<'_>) -> Option<Result<u16, Trouble>> {
        Some(Kept::new(self.arena, || listing.make())?.pinned().await)
    }

    pub async fn errand(&self, errand: Errand<'_>) -> Option<Result<Answer, Trouble>> {
        Some(Kept::new(self.arena, || errand.perform())?.pinned().await)
    }
}
