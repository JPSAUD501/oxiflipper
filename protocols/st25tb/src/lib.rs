// SPDX-License-Identifier: GPL-3.0-only

//! ST25TB, and the SRI, SRT and SRIX chips that it follows: tickets and tokens of up to 128 blocks of 4 bytes.
//!
//! They speak on the field as type B does, and choose each other in a way of their own. So [`Choosing`] is here, and the
//! rest is the same as for any family: a [`Reader`] with a [`Reading`] or a [`Writing`], and a [`Chip`] that is the card.
//!
//! What a chip does with its memory was read in ST's datasheets (DS11364 for the ST25TB04K, DS11495 for the ST25TB512-AC).
//! None of it was tried on a device.
//!
//! The chip of the Flipper has no mode in which it hears a reader of type B, so [`Chip`] has no radio to speak through.
//! Momentum has no such card at all. This one is for the tests, and for the day that somebody finds a way.
//!
//! The SRIX chips can also prove that they are no copy. That takes a secret which only their maker has, so neither
//! Momentum nor this asks for it.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod choosing;
mod file;
mod memory;
mod reader;

pub use card::Chip;
pub use choosing::{Choosing, Identity, Reader};
pub use file::{Key, Loading};
pub use memory::{Memory, Model, Place, Use};
pub use reader::{Reading, Writing};

/// What a reader says. Each command has the checksum of type B after it.
mod command {
    pub const INITIATE: [u8; 2] = [0x06, 0x00];
    /// All cards that heard [`INITIATE`] take one of 16 turns, and the first turn is now.
    pub const TAKE_TURNS: [u8; 2] = [0x06, 0x04];
    /// The next turns have their number in the other half of the byte.
    pub const TURN: u8 = 0x06;
    pub const READ: u8 = 0x08;
    pub const WRITE: u8 = 0x09;
    pub const NUMBER: u8 = 0x0B;
    pub const START_OVER: u8 = 0x0C;
    pub const SELECT: u8 = 0x0E;
    pub const GOODBYE: u8 = 0x0F;
    /// Where the system block is.
    pub const SYSTEM: u8 = 0xFF;
}
