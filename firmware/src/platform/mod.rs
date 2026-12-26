// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the one owner of something, and says
//! who may have it, and when.

#[expect(dead_code, reason = "nothing opens an area yet")]
pub mod app;
#[expect(dead_code, reason = "nothing opens an area yet")]
pub mod beacon;
#[expect(dead_code, reason = "nobody starts it yet")]
pub mod cable;
#[expect(dead_code, reason = "nothing opens an area yet")]
pub mod card;
#[expect(dead_code, reason = "the shell does not apply the settings yet")]
pub mod comfort;
pub mod condition;
pub mod ending;
#[expect(dead_code, reason = "the area with their screens is not here yet")]
pub mod notices;
#[expect(dead_code, reason = "no job has a radio yet")]
pub mod region;
#[expect(dead_code, reason = "nobody gives them their work yet")]
pub mod roles;
#[expect(dead_code, reason = "the shell does not keep its settings yet")]
pub mod settings;
#[expect(dead_code, reason = "the shell does not ask what to wear yet")]
pub mod theme;
