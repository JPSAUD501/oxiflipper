// SPDX-License-Identifier: GPL-3.0-only

//! What the messages of a CAN bus mean. A [`Signal`] says which bits of which message are the speed, and in which unit.
//! It is in a file that Momentum's CAN Tools opens too, and goes into a line of a `.dbc` file, which the programs on a
//! computer read. The messages come from a person or from a [log].
//!
//! This was written from the public description of these formats and from the files. Two things are not as in Momentum,
//! because it has them wrong: a big-endian value is read as every other program does, and a message that is too short
//! for a signal has no value for it.

#![no_std]
#![forbid(unsafe_code)]

mod dbc;
mod file;
mod id;
pub mod log;
mod number;
mod signal;
mod word;

pub use dbc::Dbc;
pub use file::{ENDS, KEYS, SignalReader, lines};
pub use id::Id;
pub use log::Message;
pub use number::{Amount, Number};
pub use signal::{Bits, Order, Side, Signal};
pub use word::Word;
