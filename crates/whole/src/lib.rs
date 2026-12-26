// SPDX-License-Identifier: GPL-3.0-only

//! What is done with the device as a whole, with no knowledge of the hardware.
//!
//! - [`Ending`] is the one way to turn off and to start again, whoever asks: work ends first, then what has to be kept is
//!   written, and each part has a limit of time, so one that hangs does not keep the device on.
//! - [`Deeds`] is one deed of [`Machine`](oxiflipper_ports::machine::Machine) at a time. It outlives the job that asked,
//!   because an erase goes on to its end.
//! - [`Wiped`] tells over the restart how an erase went.

#![no_std]
#![forbid(unsafe_code)]

mod deeds;
mod ending;
mod wiped;

pub use deeds::Deeds;
pub use ending::{End, Ending, Kind, Next, Parts, Settings, Step, Working};
pub use wiped::Wiped;
