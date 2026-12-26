// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the owner of one thing.

#[expect(dead_code, reason = "nobody starts it yet")]
pub mod cable;
#[expect(dead_code, reason = "nothing opens an area yet")]
pub mod card;
pub mod condition;
#[expect(dead_code, reason = "the area with their screens is not here yet")]
pub mod notices;
