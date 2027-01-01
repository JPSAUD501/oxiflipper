// SPDX-License-Identifier: GPL-3.0-only

//! The cards of 125 kHz: heard and sent, what they say, the `.rfid` files and the recordings that keep them, and how they
//! are written to a blank.
//!
//! Nothing here waits or touches a radio. A [`Reader`] is given pulses and says which card to believe, an [`Encoder`]
//! gives the pulses of a card without an end, and a write is a list of times for which the field is on and off. All of
//! them are in microseconds, and whole [`CYCLE`]s where the field is the clock.
//!
//! What a card says comes from outside. It is numbers, or the bytes as they are, and never text. Only a [`Country`] has
//! text, and it comes from a file on the SD card.
//!
//! The lengths, the tolerances and the layout of the bits are those of Momentum (`lib/lfrfid`), so that a card that one
//! firmware reads the other sends the same.

#![no_std]
#![forbid(unsafe_code)]

mod cards;
mod code;
mod countries;
mod decoder;
mod dump;
pub mod em4305;
mod encoder;
mod file;
mod gaps;
mod protocol;
mod raw;
mod reader;
mod register;
pub mod t5577;
mod waves;
mod wiegand;
mod words;
mod writing;

pub use cards::*;
pub use countries::{COUNTRY_KINDS, Country, CountryReader};
pub use decoder::Decoder;
pub use dump::{EmWords, Said, TBlocks};
pub use encoder::Encoder;
pub use file::{CardReader, KINDS};
pub use gaps::Gaps;
pub use protocol::{Demodulation, Protocol};
pub use raw::{Chunk, RawError, RawHeader, RawReader, Wave};
pub use reader::Reader;
pub use waves::{Waves, waves};
pub use wiegand::{Format, Numbers, Wiegand};
pub use writing::{Progress, Writing};

/// How long a wave of the field takes at 125 kHz, in microseconds.
pub const CYCLE: u32 = 8;
