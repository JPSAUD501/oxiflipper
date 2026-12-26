// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the owner of one thing.

#[expect(dead_code, reason = "nobody starts it yet")]
pub mod app;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod card;
#[expect(dead_code, reason = "nobody applies what the person chose yet")]
pub mod comfort;
pub mod condition;
#[expect(dead_code, reason = "nobody lets their screens come yet")]
pub mod notices;
