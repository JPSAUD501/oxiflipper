// SPDX-License-Identifier: GPL-3.0-only

//! What an ESP says and hears on its serial line before it runs what is in its flash.
//!
//! Each chip of Espressif has a small program in its ROM. When the chip starts with its boot pin held low, that program
//! waits for commands on the serial line, and one of them writes the flash. This is how a board gets a new firmware.
//!
//! [`Loader`] does one [`Job`] at a time, and says in [`Step`]s what it wants from the line, the clock and the file. The app
//! brings the board there with the steps of [`wiring`], and finds in [`layout`] where each file goes.
//!
//! Only the ROM is spoken to. Espressif's tool can also load a program of its own into the memory of the chip, which is
//! faster, but it is about 85 KB for all chips.

#![no_std]
#![forbid(unsafe_code)]

mod chip;
mod command;
pub mod layout;
mod loader;
mod md5;
mod slip;
pub mod wiring;

pub use chip::Chip;
pub use command::{Command, Packet, Refusal};
pub use loader::{BLOCK, Fault, Found, Job, Loader, Protection, Security, Step};

/// How fast the ROM listens after a start, in baud. It finds the speed by itself up to this.
pub const SPEED: u32 = 115_200;
/// How fast it can be told to go on with [`Job::Speed`]. What Momentum's app calls turbo.
pub const TURBO: u32 = 921_600;
