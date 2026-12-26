// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the owner of one thing.

pub mod app;
pub mod card;
pub mod comfort;
pub mod condition;
#[expect(dead_code, reason = "nobody lets their screens come yet")]
pub mod notices;
