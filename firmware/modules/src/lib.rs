// SPDX-License-Identifier: GPL-3.0-only

//! What a part of the firmware is on both sides of its door, and two parts that prove it: infrared and BadUSB.
//!
//! They are here to try the loader (firmware/examples/module_test.rs), and nobody can reach them on a device. The real
//! areas take their place, and [`door`] and [`ports`] then move to where all areas find them.

#![no_std]
#![deny(unsafe_code)]

pub mod badusb;
mod begun;
pub mod door;
pub mod entry;
pub mod infrared;
mod key_pins;
mod login_chip;
pub mod ports;

pub use begun::Begun;
pub use key_pins::KeyPins;
pub use login_chip::{Curve, LoginChip};
