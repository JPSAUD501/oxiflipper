// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of Oxiflipper: keys go in, pictures come out. Nothing here knows the hardware, so the
//! firmware and the simulator run the same code.

#![no_std]
#![forbid(unsafe_code)]

pub mod brand;
mod components;
mod frame;
mod language;
mod system;

pub use frame::{Frame, HEIGHT, WIDTH};
pub use language::Language;
pub use system::{Key, System};
