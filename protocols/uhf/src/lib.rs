// SPDX-License-Identifier: GPL-3.0-only

//! The readers of UHF tags that a board can have, and what they say of a tag.
//!
//! These tags follow EPC Gen2 (ISO 18000-63), between 860 and 960 MHz, which no radio of the Flipper can reach. A [`Tag`]
//! has four [`Bank`]s: its code, the number of its chip, two passwords, and sometimes a memory of the person.
//!
//! - The YRM100 has the chip M100, and speaks for itself: [`frame`] is what goes over its line, and [`m100`] does whole
//!   [`Job`](m100::Job)s in steps.
//! - The M6E Nano and the M7E Hecto need a library that does not fit here. A Raspberry Pi Zero runs it, and says in lines of
//!   text what it found: see [`bridge`].
//!
//! [`saved`] is a line of the file that keeps the tags.

#![no_std]
#![forbid(unsafe_code)]

pub mod bridge;
pub mod frame;
pub mod m100;
pub mod saved;
mod tag;

pub use tag::{Bank, Control, Epc, Lock, Passwords, Region, Tag, Target, Words, crc};
