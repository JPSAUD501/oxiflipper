// SPDX-License-Identifier: GPL-3.0-only

//! What stands between a sound and the registers of the speaker's timer. The driver in `firmware/src/speaker.rs` moves
//! numbers, and everything that decides something about them is here:
//!
//! - [`Wave`] is a tone in the steps that the timer has.
//! - [`Notes`] says which note of a tune is heard now, and how loud.
//! - [`Pace`] makes pulses of samples, and [`Ring`] says where the next one goes and what was played already.
//! - [`Pulses`] makes samples of what a radio heard.

#![no_std]
#![forbid(unsafe_code)]

mod notes;
mod pace;
mod pulses;
mod ring;
mod wave;

pub use notes::{Heard, Notes};
pub use pace::Pace;
pub use pulses::Pulses;
pub use ring::Ring;
pub use wave::Wave;

/// How fast the timer counts.
pub const CLOCK: u32 = 64_000_000;
