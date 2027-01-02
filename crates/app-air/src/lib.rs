// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card does with the infrared light and the radio, over the ports of the device. `sandbox` decides
//! before what the app may do, so here is only how it is done, and what the hardware and the region have to say to it.
//!
//! No app needs all of it at a time, and beside a large one there is no room for it. So there is a driver for each thing
//! that an app does: [`Light`], [`Hears`], [`Packets`], [`Sends`], and [`Knows`], which only answers. Whoever opens the app
//! has one of the first four in memory at a time. What has to go on from one to the next is in [`Air`], which also
//! says when another one has to come.
//!
//! What goes out has an end, whatever the app does: see [`LONGEST`].

#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

mod budget;
mod card;
mod desk;
mod hear;
mod hears;
mod knows;
mod light;
mod packets;
mod parts;
mod pulses;
mod sends;
mod state;
#[cfg(test)]
mod tests;

pub use budget::LONGEST;
pub use desk::{Desk, Long, Short};
pub use hears::Hears;
pub use knows::Knows;
pub use light::Light;
pub use packets::Packets;
pub use parts::{Opens, Parts, Rules, Vault};
pub use sends::{Sends, Tools};
pub use state::{Air, Comes, part_of};
