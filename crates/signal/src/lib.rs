// SPDX-License-Identifier: GPL-3.0-only

//! What every protocol made of pulses shares: the pulse, how a code is heard and sent, and the bits and checksums that
//! more than one family needs. It knows no protocol and no hardware.

#![no_std]
#![forbid(unsafe_code)]

pub mod bits;
mod carrier;
mod checksum;
mod code;
mod every;
mod join;
mod manchester;
mod pulse;
pub mod varint;

pub use carrier::Carrier;
pub use checksum::{Crc, Digest};
pub use code::{Decoder, Encoder, Repeat, Source};
pub use every::without_every;
pub use join::{Debounce, Joined};
pub use manchester::{Manchester, OutOfStep, Width};
pub use pulse::{Level, Pulse};
