// SPDX-License-Identifier: GPL-3.0-only

//! What an update needs of this device, with the memory to unpack an archive, which is only lent while a package is read.
//! What speaks against a package, and how one gets to the updater, is in `crates/packages`.
//!
//! Nothing here writes to the flash. The updater does that, after the device ended as it always does.

use core::{
    alloc::Layout,
    mem::MaybeUninit,
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

use oxiflipper_packages::{OnCard, Ports, Settings, screen_after, untold};
use oxiflipper_ports::Card;
use oxiflipper_storage::Error;
use oxiflipper_update::Workspace;

use super::{battery::Kept, clock::Ticking, machine::Machine, store::Store};
use crate::arena::{Arena, Block};

/// As the [`Machine`], it is for one job at a time.
pub struct Updates {
    machine: &'static Machine,
    arena: &'static Arena,
}

/// The 37 KB to read a package or a copy of the settings, until this is dropped.
pub struct Space<'a> {
    place: NonNull<Workspace>,
    _block: Block<'a>,
}

impl Deref for Space<'_> {
    type Target = Workspace;

    fn deref(&self) -> &Workspace {
        // SAFETY: `Updates::space` made it there, and the block is nobody else's until this is dropped.
        unsafe { self.place.as_ref() }
    }
}

impl DerefMut for Space<'_> {
    fn deref_mut(&mut self) -> &mut Workspace {
        // SAFETY: as above, and who has this alone has the block alone.
        unsafe { self.place.as_mut() }
    }
}

impl Updates {
    pub const fn new(machine: &'static Machine, arena: &'static Arena) -> Self {
        Self { machine, arena }
    }

    pub fn ports<'p>(&self, card: &'p dyn Card) -> Ports<'p> {
        Ports { card, clock: &Ticking, battery: &Kept, machine: self.machine }
    }

    /// None while something else has the memory.
    pub fn space(&self) -> Option<Space<'_>> {
        let block = self.arena.block(Layout::new::<Workspace>())?;
        let mut place = block.start().cast::<MaybeUninit<Workspace>>();
        // SAFETY: the block is as large and as aligned as this, any bits are a place that nobody wrote to, and nobody else
        // has it.
        let place = NonNull::from(unsafe { place.as_mut() }.write(const { Workspace::new() }));
        Some(Space { place, _block: block })
    }

    /// The screen that says how the last update ended, when the person did not see that yet. Whoever has the card asks once
    /// it is there, and the shell shows it as soon as it can: `Shell::says_after_start`. Opening it is what makes it told.
    pub async fn screen_after(&self, card: &dyn Card, store: &Store) -> Result<Option<&'static str>, Error> {
        let settings = if store.has_lost() { Settings::Lost } else { Settings::Kept };
        let card = &mut OnCard::new(card, None);
        if untold(card, settings).await?.is_none() {
            return Ok(None);
        }
        screen_after(card).await.map(Some)
    }
}
