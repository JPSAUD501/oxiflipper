// SPDX-License-Identifier: GPL-3.0-only

//! Epson's E0C6S46, a computer of four bits from the nineties that is in many small toys. It runs the program of one,
//! instruction by instruction, with the time that each takes.
//!
//! It is written from two manuals of Epson: "E0C6200/6200A Core CPU Manual" (MF297-06a) for the instructions, and
//! "E0C6S46 Technical Manual" (MF1049-01a) for all that is around them. What they leave open is said where it is decided.
//!
//! Nothing here waits or knows what time it is: [`Chip::step`] runs one instruction and says how many of the
//! [`CLOCK`] cycles in a second it took. Whoever calls it keeps the pace, draws the display and plays the buzzer.
//!
//! What a toy with three keys has no use for is not here: the serial port, the stopwatch, the watchdog, and the second,
//! faster clock. A program can write to their registers, and nothing comes of it.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod buzzer;
mod chip;
mod instruction;
mod registers;
mod rom;
mod state;

#[cfg(test)]
mod tests;

pub use buzzer::Tone;
pub use chip::{Chip, Stop};
pub use rom::{Rom, RomFault};
pub use state::{DISPLAY, Interrupt, MEMORY, REGISTERS, Source, State};

/// Cycles in a second.
pub const CLOCK: u32 = 32_768;
