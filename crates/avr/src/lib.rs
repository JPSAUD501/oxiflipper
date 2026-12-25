// SPDX-License-Identifier: GPL-3.0-only

//! AVR chips, those of the Arduino, over the pins with which they are programmed while RESET holds them: which there are,
//! how to read, erase and write one, its fuses, the files in which all that is saved, and the language of a computer that
//! wants a programmer.
//!
//! Nothing here knows a pin or waits. A job says what it wants next as a [`Step`], and is given what came back when it is
//! asked again:
//!
//! ```
//! use oxiflipper_avr::{Chip, Fault, LONGEST_EXCHANGE, Level, Memory, Read, Step};
//!
//! trait Pins {
//!     fn take(&mut self, reset: Level, clock: u32);
//!     fn set_reset(&mut self, level: Level);
//!     fn wait(&mut self, milliseconds: u16);
//!     fn exchange(&mut self, sent: &[u8], heard: &mut [u8]);
//!     fn release(&mut self);
//! }
//!
//! fn dump(chip: &Chip, pins: &mut impl Pins, mut keep: impl FnMut(&[u8])) -> Result<(), Fault> {
//!     let mut read = Read::new(chip, Memory::Flash, 0..chip.flash);
//!     let mut heard = [0; LONGEST_EXCHANGE];
//!     let mut count = 0;
//!     loop {
//!         let step = read.step(&heard[..count]);
//!         count = 0;
//!         match step {
//!             Step::Take { reset, clock } => pins.take(reset, clock),
//!             Step::Reset(level) => pins.set_reset(level),
//!             Step::Wait(milliseconds) => pins.wait(milliseconds),
//!             Step::Exchange(bytes) => {
//!                 count = bytes.len();
//!                 pins.exchange(bytes, &mut heard[..count]);
//!             }
//!             Step::Content { bytes, .. } => keep(bytes),
//!             Step::Release => pins.release(),
//!             Step::Done(end) => return end,
//!         }
//!     }
//! }
//! ```
//!
//! The way to read or write a chip is always the same:
//!
//! 1. [`Enter`] holds the chip in RESET, and says its [`Signature`]. [`find`] has the models with it.
//! 2. [`Read`], [`ReadFuses`], [`Write`], [`Verify`] and [`WriteFuses`], as many as it takes. A program is compared
//!    before the fuses are written, because the lock bits can forbid it to be read.
//! 3. To let go of it: [`Step::Reset`] with [`Level::High`], and then [`Step::Release`]. That is also the way out when a
//!    person stops a job, at any step.
//!
//! **Nothing starts another thing.** The flash is written where it was erased, and [`Erase`] is a job of its own that the
//! app starts when a person asked for it. After it comes [`Enter`] again.
//!
//! The order of the steps is that of the app AVR ISP of Momentum, and [`CHIPS`] is its table. What it does not get right
//! and we do:
//!
//! - It puts the bytes of a `.hex` file one after the other, and does not look at the address that each line has. So a
//!   program with a gap, such as one with a bootloader, ends up in the wrong place.
//! - It goes on writing to a chip that takes nothing, and finds out when it compares all of it. [`Write`] ends at the
//!   first page.
//! - It writes a page once for each line of the file. Here [`hex::Blocks`] joins them first.
//! - Reading an old chip without pages never ends there, and it writes to one without waiting.
//!
//! A chip that takes its clock from a crystal answers only while it has one. When there is none, give it
//! [`RESCUE_CLOCK`] on its pin XTAL1.

#![no_std]
#![forbid(unsafe_code)]

mod chip;
mod dump;
mod enter;
mod fuses;
pub mod hex;
mod instruction;
mod memory;
mod programmer;
mod step;
mod table;

pub use chip::{Chip, Fuse, Fuses, Memory, Signature, find};
pub use dump::{Dump, DumpReader, KINDS, Name};
pub use enter::{Enter, Entered, Erase};
pub use fuses::{ReadFuses, WriteFuses};
pub use memory::{LONGEST_WRITE, Read, Verify, Write};
pub use programmer::{Programmer, Turn};
pub use step::{LONGEST_EXCHANGE, Level, Step};
pub use table::CHIPS;

/// So many clocks in a second, half of the time high, wake up a chip whose crystal is missing.
pub const RESCUE_CLOCK: u32 = 4_000_000;

/// Why a job ended before its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The chip is not the one from before: somebody pulled it out, or its clock stopped.
    OtherChip(Signature),
    /// The byte at this address is not what was written. The flash was not erased, or the chip is locked or worn out.
    Unwritten(u32),
    /// The fuse has something else than what was written. Bits that a chip does not have always read as one, so a value
    /// from elsewhere can be right and still not be found.
    Unset { fuse: Fuse, found: u8 },
    /// The fuses read differently each time.
    Unsteady,
}
