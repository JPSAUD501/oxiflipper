// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card does with the infrared light and the radio, over the ports of the device. `sandbox` decides
//! before what the app may do, so here is only how it is done, and what the hardware and the region have to say to it.
//!
//! [`AppAir`] is all that one app has of the two. Three work with it, side by side in one task:
//!
//! - [`Hand`] does what the app asks for, while the app waits. When it is dropped, all of it is over.
//! - [`AppAir::run`] has the hardware, for as long as there is something to do with it, and never longer.
//! - The host of the app tells it what [`AppAir::next`] gives, and says here which keys and locks the person used.
//!
//! What goes out has an end, whatever the app does: see [`LONGEST`].

#![no_std]
#![forbid(unsafe_code)]

mod budget;
mod card;
mod hand;
mod hear;
mod parts;
mod run;
mod send;
mod state;

pub use budget::LONGEST;
pub use hand::Hand;
pub use parts::{Air, Opens, Parts, Rules, Vault};
pub use state::{AppAir, Next, Room, Space};
