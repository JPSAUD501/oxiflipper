// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the owner of one thing.

#[allow(dead_code, reason = "only the examples open it yet")]
pub mod card;
#[expect(dead_code, reason = "the shell does not apply the settings yet")]
pub mod comfort;
pub mod condition;
#[expect(dead_code, reason = "whoever starts the tasks does not run it yet")]
pub mod console;
#[expect(dead_code, reason = "the area with their screens is not here yet")]
pub mod notices;
