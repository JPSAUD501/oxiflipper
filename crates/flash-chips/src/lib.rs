// SPDX-License-Identifier: GPL-3.0-only

//! Memory chips of the 25 series and their kin, with eight legs, on SPI: which there are, and how to read, erase, write
//! and compare one.
//!
//! Nothing here knows a pin or waits. A [`Detect`] or a [`Job`] says what it wants next as a [`Step`], and is given what
//! the chip answered when it is asked again:
//!
//! ```
//! use oxiflipper_flash_chips::{Chip, Fault, Job, Step, Then};
//!
//! /// `spi` selects the chip, sends the first bytes and then those of the file, reads into the buffer, and lets go.
//! fn dump(
//!     chip: &Chip,
//!     mut spi: impl FnMut(&[u8], &[u8], &mut [u8]),
//!     mut keep: impl FnMut(&[u8]),
//! ) -> Result<(), Fault> {
//!     let mut buffer = [0; 512];
//!     let mut heard = 0;
//!     let mut job = Job::read(chip, chip.size, buffer.len());
//!     loop {
//!         match job.step(&buffer[..heard]) {
//!             Step::Exchange { send, then } => {
//!                 heard = then.reads();
//!                 spi(&send, &[], &mut buffer[..heard]);
//!                 if let Then::Content(_) = then {
//!                     keep(&buffer[..heard]);
//!                 }
//!             }
//!             Step::Wait(_milliseconds) => heard = 0,
//!             Step::Done(end) => return end,
//!         }
//!     }
//! }
//! ```
//!
//! **Erasing and writing are jobs of their own.** None of them starts another one, so nothing is erased because somebody
//! wanted to write. A chip has to be erased before it is written, except a DataFlash.
//!
//! **A dump is what is in the chip, byte by byte,** in a `.bin` file with nothing around it.
//!
//! The commands and the order in which they come are those of the app SPI Mem Manager, and [`CHIPS`] is its table. What
//! it does not get right and we do, each from the datasheet that is named where it is done:
//!
//! - More than 16 MiB. Its addresses have three bytes, so it reads the first 16 MiB again and again.
//! - The chips of SST and PCT. They wake up protected, and are written in words. It says that it has erased one that did
//!   nothing, and writes it byte by byte.
//! - The AT45DB. They count in pages of 264 or 528 bytes, and have commands of their own to be written and erased.
//! - The end of a file that does not fill a page. It writes what was in its memory after it.
//!
//! On the wire it is SPI mode 0 with the highest bit first. All of them can be read at [`CLOCK`].

#![no_std]
#![forbid(unsafe_code)]

mod chip;
mod job;
mod step;
mod table;

pub use chip::{Chip, Id, Vendor, Writes, find};
pub use job::{Detect, Fault, Job, difference};
pub use step::{Head, Span, Step, Then};
pub use table::CHIPS;

/// So many clocks in a second are not too fast for any of these chips. The slowest that we know of is the first M25P05,
/// with 20 MHz. A long wire asks for less, and Momentum's app has 2 MHz.
pub const CLOCK: u32 = 20_000_000;
