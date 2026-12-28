// SPDX-License-Identifier: GPL-3.0-only

//! The CC1101, the chip of Sub-GHz: the one inside the Flipper, and the one of a module on its header.
//!
//! ```text
//! Radio (asleep) --tune--> Tuned (silent) --receive--> Receiving
//!       ^                     ^           --send-----> Sending
//!       |                     '-----stop------------------'
//!       '------------off, or a step that failed-----------'
//! ```
//!
//! Each state owns the chip, and a step takes one and gives the next. So whoever uses the chip for longer than a function
//! keeps a value and nothing that points into another. Any state but the first puts the chip to sleep when it is dropped,
//! so a job that is dropped anywhere leaves nothing on, and no code has to remember to stop. A step that fails does the
//! same, and gives the [`Radio`] back with its reason.
//!
//! To send takes the [`Rules`] of the person's device and its [`Airtime`] each time, so nothing can go on the air without
//! asking them, and nothing is on the air without being counted. The [`Law`] of the device has both.
//!
//! Whoever is asked for one thing after another, by somebody who does not know these states, keeps a [`Tuner`], which goes
//! from any of them to any other.
//!
//! What a job does with the data pin is not here. Pulses belong to a timer, and the timer to whoever holds the pin.
//!
//! # Why steps block and packets do not
//!
//! A step writes registers and waits for the chip to calibrate: from one to three milliseconds, far less than a frame.
//! Whoever asks for a frequency gets the next one, or the reason why not, as an answer and not as something to wait for,
//! and a chip that is dropped has to be stopped without waiting in any case. A chip that does not get there is given up
//! after two milliseconds, and a module that is gone costs two more to put to rest. A packet comes when it comes, so that
//! is awaited, and so is one that goes.
//!
//! So the bus is [`embedded_hal::spi::SpiBus`], which Embassy has for both of its modes. It is the bus and not a
//! `SpiDevice`, because the chip says that it woke up on the data line of the bus, between being selected and the first
//! bit, and a `SpiDevice` cannot look at it there.

#![no_std]
#![forbid(unsafe_code)]

mod airtime;
mod asked;
mod chip;
mod frequency;
mod law;
mod power;
mod preset;
mod radio;
mod region;
mod registers;
mod rules;
mod tuner;

pub use airtime::{Airtime, OnAir};
pub use chip::{Board, Front, Wiring};
pub use embedded_hal::spi::{ErrorKind, MODE_0 as BUS_MODE};
pub use frequency::{Frequency, Path};
pub use law::{Damaged, Law, Switches};
pub use power::AMPLIFIER_ADDS;
pub use preset::{Direct, Packets, Preset, Problem};
pub use radio::{
    DataPin, Failed, Identity, LONGEST_PACKET, Payload, Pull, Radio, Received, Receiving, Sending, Strength, Trouble,
    Tuned,
};
pub use region::Region;
pub use registers::{Register, Registers};
pub use rules::{Band, Place, Range, Refusal, Rules};
pub use tuner::{Station, Tuner};

/// In hertz. The data sheet allows 9 MHz for a byte or two, and this when more go in a row without a pause (table 22).
/// Upstream runs the bus at 8 MHz.
pub const FASTEST_BUS: u32 = 6_500_000;
