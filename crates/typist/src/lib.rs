// SPDX-License-Identifier: GPL-3.0-only

//! The device is one keyboard at a time. A script types on it through [`Keyboard`](oxiflipper_ports::Keyboard), and a
//! remote through [`Computer`](oxiflipper_ports::computer::Computer). [`Typist`] is behind both.
//!
//! - It decides who has the keyboard, and takes the cable or the radio for that one. A script comes first, and a remote
//!   that is still open goes on after it.
//! - It lets go of the keys when a job ends, however that ends, and gives the way back a little later.
//! - A report waits in one place until the [`Wire`] took it. So nothing is lost in a line when the computer goes away.
//!
//! The firmware says what the [`Ways`] and the wires are. Each time that the keyboard is something new on one of them is a
//! turn with a number of its own, so what is left of the one before does not get in the way.

#![no_std]
#![forbid(unsafe_code)]

mod desk;
mod typist;
mod ways;
mod wire;

pub use typist::Typist;
pub use ways::{Owner, Standing, Ways, What};
pub use wire::Wire;
