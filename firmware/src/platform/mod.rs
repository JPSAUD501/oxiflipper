// SPDX-License-Identifier: GPL-3.0-only

//! Who has each part of the device while areas, apps and programs ask for it. Each file is one owner.

#[expect(dead_code, reason = "the shell does not apply the settings yet")]
pub mod comfort;
pub mod condition;
#[expect(dead_code, reason = "the area with their screens is not here yet")]
pub mod notices;
