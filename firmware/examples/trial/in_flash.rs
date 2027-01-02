// SPDX-License-Identifier: GPL-3.0-only

//! The memory of the firmware for a trial that has all of its few areas in its own flash, and no part on the card.

use oxiflipper_modules::Manifest;

use crate::{
    arena::Arena,
    rooms::{Rooms, Shelves},
};

pub type InFlash = Rooms<false>;

/// Only once.
pub fn in_flash(arena: &'static Arena) -> InFlash {
    Rooms(Shelves::start(arena, &Manifest::NONE))
}
