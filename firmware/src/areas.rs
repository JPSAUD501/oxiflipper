// SPDX-License-Identifier: GPL-3.0-only

//! What the areas want of the device, and who does it. This is the one place where an area is given its ports.
//!
//! None of them has its ports yet, so each order comes back as something that the device cannot do.

use oxiflipper_catalog::{System, Work};

pub use oxiflipper_catalog::Areas;
use oxiflipper_ui::{Ending, Order, oxi::ProblemCode};

use crate::{header::serial::Which, ports::given::Given, rooms::Rooms};

pub type App = System<Rooms>;

/// How many things that a job found wait for the screen to look. The job waits when there are more.
pub const FACTS: usize = 4;
/// How many jobs go on beside the one in front.
pub const SIDES: usize = 0;

pub type Running<'f> = oxiflipper_foreman::Running<'f, Areas, FACTS>;

/// The port of the header where a module may say that it is there, as the person chose.
pub fn waits_for_modules_on(app: &App) -> Option<Which> {
    oxiflipper_catalog::waits_for_modules_on(app).map(Which::from)
}

/// Does it with what the device has, until it is done or [`Running::stop`] says so. What it opens is at rest when this
/// ends, also when it is dropped halfway.
///
/// [`Running::stop`]: oxiflipper_app::Running::stop
pub async fn work(_: &Running<'_>, _: &Order<Work>, _: &mut Given) -> Ending {
    Ending::Failed(ProblemCode::Unsupported)
}
