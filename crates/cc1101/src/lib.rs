// SPDX-License-Identifier: GPL-3.0-only

//! The CC1101, the chip of Sub-GHz: the one inside the Flipper, and the one of a module on its header.
//!
//! A [`Radio`] is the chip for whoever has it. It rests, is silent where it was tuned, listens or sends, and each call goes
//! from any of these to any other. It puts the chip to sleep when it is dropped, so a job that is dropped anywhere leaves
//! nothing on, and no code has to remember to stop. A step that fails does the same.
//!
//! To send takes the [`Rules`] of the person's device and its [`Airtime`] each time, so nothing can go on the air without
//! asking them, and nothing is on the air without being counted. The [`Law`] of the device has both.
//!
//! What a job does with the data pin is not here. Pulses belong to a timer, and the timer to whoever holds the pin.
//!
//! # Why steps block and packets do not
//!
//! A step writes registers and waits for the chip to calibrate: from one to three milliseconds, far less than a frame.
//! Whoever asks for a frequency gets the next one, or the reason why not, as an answer and not as something to wait for,
//! and a chip that is dropped has to be stopped without waiting in any case. A chip that does not get there is given up
//! after two milliseconds, and a module that is gone costs two more to put to rest. A packet comes when it comes, so
//! whoever wants one looks again each millisecond and lets others work in between, and the same for one that goes.
//!
//! What the driver asks of a [`Board`] is one value with plain calls. Both chips of a device are of one type there, so the
//! code is in flash once.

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
mod station;

pub use airtime::{Airtime, OnAir};
pub use chip::{Board, Front};
pub use frequency::{Frequency, Path};
pub use law::{Damaged, Law, Switches};
pub use power::AMPLIFIER_ADDS;
pub use preset::{Direct, Packets, Preset, Problem};
pub use radio::{DataPin, Identity, LONGEST_PACKET, Payload, Pull, Radio, Received, Strength, Trouble};
pub use region::Region;
pub use registers::{Register, Registers};
pub use rules::{Band, Place, Range, Refusal, Rules};
pub use station::Station;

/// In hertz. The data sheet allows 9 MHz for a byte or two, and this when more go in a row without a pause (table 22).
/// Upstream runs the bus at 8 MHz.
pub const FASTEST_BUS: u32 = 6_500_000;
