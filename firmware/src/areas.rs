// SPDX-License-Identifier: GPL-3.0-only

//! What the areas want of the device, and who does it. This is the one place where an area is given its ports.
//!
//! No area that is open yet has work, so there is nothing to choose between. The first one that has some does not compile
//! until both functions say what becomes of it.

use oxiflipper_app::Needs;
use oxiflipper_catalog::{System, Work};
use oxiflipper_ui::{Ending, Order};

use crate::ports::given::Given;

pub type App = System;

/// How many things that a job found wait for the screen to look. The job waits when there are more.
pub const FACTS: usize = 4;
/// How many jobs go on beside the one in front.
pub const SIDES: usize = 0;

pub type Running<'f> = oxiflipper_foreman::Running<'f, App, FACTS>;

/// The parts of the device that this work uses.
#[expect(unreachable_code, reason = "no area that is open has work")]
pub fn needs(work: &Work) -> Needs {
    match work.clone() {}
}

/// Does it with what the device has, until it is done or [`Running::stop`] says so. What it opens is at rest when this
/// ends, also when it is dropped halfway.
///
/// [`Running::stop`]: oxiflipper_app::Running::stop
pub async fn work(_: &Running<'_>, order: &Order<Work>, _: &mut Given) -> Ending {
    match order.work.clone() {}
}
