// SPDX-License-Identifier: GPL-3.0-only

//! As `src/areas.rs`, with what the finished firmware has of it.

pub use oxiflipper_catalog::Areas;
use oxiflipper_catalog::System;

use crate::{header::serial::Which, rooms::Rooms};

pub type App = System<Rooms>;
/// What the works of an area keep, in the room of that area.
pub type Held = oxiflipper_catalog::Held<Rooms>;

pub const FACTS: usize = 4;
pub const SIDES: usize = 4;

pub type Running<'f> = oxiflipper_foreman::Running<'f, Areas, FACTS>;

pub fn waits_for_modules_on(app: &App) -> Option<Which> {
    oxiflipper_catalog::waits_for_modules_on(app).map(Which::from)
}
