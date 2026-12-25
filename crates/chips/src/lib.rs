// SPDX-License-Identifier: GPL-3.0-only

//! The sensors and radios that people wire to the pins, one module for each app that uses them: what the chip is told,
//! what its answers mean, and the files that the app keeps.
//!
//! Nothing here touches a bus, waits or draws. A driver is a [`Chip`]: it says the next [`Step`], whoever has the bus
//! carries it out and gives back the answer, and now and then the answer is a fact. So one loop serves all of them:
//!
//! ```
//! # use oxiflipper_chips::{Chip, Failed, LONGEST_READ, Step};
//! # fn carry_out(address: Option<u8>, step: Step, room: &mut [u8]) -> Result<&[u8], Failed> { Err(Failed) }
//! fn turn<C: Chip>(chip: &mut C) -> Option<C::Fact> {
//!     let mut room = [0; LONGEST_READ];
//!     let answer = carry_out(chip.address(), chip.step(), &mut room);
//!     chip.answer(answer)
//! }
//! ```
//!
//! A chip that is unplugged and comes back is found and set up again by its driver. The tables are small and stay in
//! the code: none is worth a file on the card.

#![no_std]
#![forbid(unsafe_code)]

pub mod as7331;
mod bus;
pub mod ina;
pub mod kt0803;
pub mod light;
pub mod motion;
pub mod tea5767;
pub mod wii;

pub use bus::{Bytes, Chip, Failed, LONGEST_READ, Step};
