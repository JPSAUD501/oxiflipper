// SPDX-License-Identifier: GPL-3.0-only

//! As `src/areas.rs`, with what the finished firmware has of it.

pub use oxiflipper_catalog::Areas;
use oxiflipper_catalog::System;

use oxiflipper_ui::Shapes;

use crate::{
    header::serial::Which,
    rooms::{Erased, Rooms},
};

pub type App = System<Rooms>;
/// What the works of an area keep, in the room of that area.
pub type Held = Erased<()>;

pub const FACTS: usize = Shapes::FACTS;
pub const SIDES: usize = 4;

pub type Running<'f> = oxiflipper_foreman::Running<'f, Areas, Rooms, FACTS>;

pub fn waits_for_modules_on(app: &App) -> Option<Which> {
    oxiflipper_catalog::waits_for_modules_on(app).map(Which::from)
}
