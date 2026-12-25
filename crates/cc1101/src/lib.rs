// SPDX-License-Identifier: GPL-3.0-only

//! The CC1101, the chip of Sub-GHz: the one inside the Flipper, and the one of a module on its header.
//!
//! ```text
//! Radio (asleep) --tune--> Tuned (silent) --receive--> Receiving
//!                                         --send-----> Sending, or a packet that is gone
//! ```
//!
//! Each arrow gives a value, and dropping it goes back: from the air to silence, and from silence to sleep. So a job that
//! is dropped at any `await` leaves nothing on, and no code has to remember to stop. To send takes the [`Rules`] of the
//! person's device each time, so nothing can go on the air without asking them.
//!
//! What a job does with the data pin is not here. Pulses belong to a timer, and the timer to whoever holds the pin.
//!
//! # Why transfers block and waits do not
//!
//! A transfer is one to nine bytes, and up to 64 for a packet: from 2 to 80 us on the bus. Going through the executor
//! would cost about as much, for each of the thirty or so that tuning takes. And a value that is dropped cannot wait, so
//! the blocking way has to be there in any case. What takes long is the chip itself, up to a millisecond to calibrate and
//! any time at all for a packet, and those are awaited. So the bus is [`embedded_hal::spi::SpiBus`], which Embassy has
//! for both of its modes, and the time is [`embedded_hal_async::delay::DelayNs`].
//!
//! It is the bus and not a `SpiDevice`, because the chip says that it woke up on the data line of the bus, between being
//! selected and the first bit, and a `SpiDevice` cannot look at it there.

#![no_std]
#![forbid(unsafe_code)]

mod chip;
mod frequency;
mod preset;
mod radio;
mod registers;
mod rules;

pub use chip::{Board, Front, Wiring};
pub use embedded_hal::spi::{ErrorKind, MODE_0 as BUS_MODE};
pub use frequency::{Frequency, Path};
pub use preset::{Direct, Packets, Preset, Problem};
pub use radio::{
    DataPin, Identity, LONGEST_PACKET, Payload, Pull, Quality, Radio, Received, Receiving, Sending, Strength, Trouble,
    Tuned,
};
pub use registers::{Register, Registers};
pub use rules::{Band, Place, Range, Refusal, Rules};

/// In hertz. The data sheet allows 9 MHz for a byte or two, and this when more go in a row without a pause (table 22).
/// Upstream runs the bus at 8 MHz.
pub const FASTEST_BUS: u32 = 6_500_000;
