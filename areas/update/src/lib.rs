// SPDX-License-Identifier: GPL-3.0-only

//! The update of the firmware, and what to do when it goes wrong. It is not begun: how to begin is in
//! docs/architecture/areas.md.

#![no_std]
#![forbid(unsafe_code)]

pub type Update = oxiflipper_ui::Planned;
