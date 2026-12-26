// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the owner of one thing.

#[expect(dead_code, reason = "nothing opens an area yet")]
pub mod card;
pub mod condition;
pub mod ending;
#[expect(dead_code, reason = "nobody lets their screens come yet")]
pub mod notices;
pub mod rooms;
