// SPDX-License-Identifier: GPL-3.0-only

//! What a part of the firmware is on both sides of its door, the two halves of the script engine, and two areas that prove
//! it: infrared and BadUSB.
//!
//! The areas are here to try the loader (firmware/examples/module_test.rs), and nobody can reach them on a device. The real
//! areas take their place, and [`door`] and [`ports`] then move to where all areas find them.

#![no_std]
#![deny(unsafe_code)]

pub mod badusb;
pub mod door;
pub mod entry;
pub mod infrared;
mod lent;
pub mod ports;
pub mod script;
