// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top of the device: what each one can do, and what their driver has to work out before it touches the chip.
//! The driver is in `firmware/src/header`.
//!
//! - [`Pin`] is a pin by its number, by the name on the case or by the one of the chip, with what it can do.
//! - [`Line`] is the speed and the format of a serial port, and what its registers need for it.
//! - [`Ear`] keeps account of the bytes that DMA puts into a ring: which are new, which were lost, and where the line was
//!   wrong. It is the answer to a reader that comes late.
//! - [`Trace`] counts what a pin did, and [`Stays`] keeps how long it stayed at each level.
//! - [`Hearing`] makes pulses of the edges of one pin, and says when it went silent.
//! - [`Spy`] makes bytes of what others say on I2C.
//! - [`Pulses`] is a frequency and a duty as a timer takes them, and what comes out in the end.
//! - [`Source`] and [`Divider`] are a clock of the chip that something outside can have.
//! - [`Factory`] and [`Scale`] turn what the converter says into volts and degrees.
//! - [`Moment`] is a time in microseconds, from a clock that is coarse and one that goes round.
//! - [`Lending`] is who has which [`Parts`], and who has to let go of them.
//! - [`FiveVolts`] is when the battery feeds pin 1, for whom, and why it stopped.
//! - [`Wiegand`] makes codes of what a reader of doors does to its two wires.

#![no_std]
#![forbid(unsafe_code)]

mod bus;
mod clock;
mod ear;
mod five_volts;
mod hearing;
mod lending;
mod line;
mod moment;
mod parts;
mod pin;
mod pulses;
mod trace;
mod volts;
mod wiegand;

pub use bus::{Said, Spy};
pub use clock::{Divider, Source, nearest};
pub use ear::{Ear, Heard, Wrong};
pub use five_volts::{Do, FiveVolts, Seen, Share, State, Why};
pub use hearing::Hearing;
pub use lending::{Lending, Lost, Manner};
pub use line::{Line, Parity, Registers, Stop, Unfit};
pub use moment::Moment;
pub use parts::Parts;
pub use pin::Pin;
pub use pulses::{Beat, Duty, Pulses};
pub use trace::{Stays, Trace};
pub use volts::{Factory, Scale};
pub use wiegand::{Bits, Unread, Wiegand};
