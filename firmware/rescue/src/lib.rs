// SPDX-License-Identifier: GPL-3.0-only

//! The hardware for `crates/rescue` and `crates/update`, without interrupts, tasks or anything that waits by itself.
//!
//! - `resident` is at the start of the flash. It starts the firmware, or the updater that is on the card, or waits for the
//!   person as the recovery.
//! - `updater` runs from RAM and writes the flash. Upstream can start it too, which is how the first one gets here.

#![no_std]

mod card;
pub mod clock;
mod display;
mod flash;
pub mod jump;
pub mod kept;
mod keys;
pub mod light;
mod memory;
pub mod pins;
mod port;
pub mod radios;

/// As the firmware calls it, which has `port` too.
use stm32_metapac as pac;

pub use card::{Slot, has_card, open_slot};
pub use display::Display;
pub use flash::{Chip, options};
pub use keys::Keys;
