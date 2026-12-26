// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the one owner of something, and says
//! who may have it, and when.

#[expect(dead_code, reason = "no area that is open turns it on or off")]
pub mod beacon;
pub mod cable;
pub mod card;
pub mod chosen;
pub mod comfort;
pub mod condition;
pub mod ending;
pub mod jobs;
#[expect(dead_code, reason = "the area with their screens is not here yet")]
pub mod notices;
pub mod plugged;
pub mod presence;
#[expect(dead_code, reason = "no area that is open takes the radio")]
pub mod roles;
