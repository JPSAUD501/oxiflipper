// SPDX-License-Identifier: GPL-3.0-only

//! The memory of the firmware for a trial that has all of its few areas in its own flash, and no part on the card.

use oxiflipper_modules::{Build, Manifest};

use crate::{
    arena::Arena,
    rooms::{Rooms, Shelves},
};

static NO_PARTS: Manifest = Manifest { build: Build([0; 16]), lent: &[], modules: &[] };

pub type InFlash = Rooms<false>;

/// Only once.
pub fn in_flash(arena: &'static Arena) -> InFlash {
    Rooms(Shelves::start(arena, &NO_PARTS))
}
