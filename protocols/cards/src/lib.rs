// SPDX-License-Identifier: GPL-3.0-only

//! What a card says about itself: the money on it, its last trips, who gave it out.
//!
//! The other crates read a card and know nothing of what its bytes are for. Here a function for each kind of card takes
//! that memory and gives facts: amounts, days, numbers, and the names of lines and stations as they are written there.
//! None of it is a sentence, so whoever shows it has its own words in both languages. [`Known`] tries them all.
//!
//! Most cards were read as a whole before anybody asks here. A DESFire is as well, and those parsers also say with a
//! constant which application and files they need, for a reader that is in a hurry. Two kinds need to be asked in their
//! own way, and have a [`Talk`](oxiflipper_nfc::blocks::Talk) here: [`calypso::Reading`] and [`type4::tmoney::Reading`].
//!
//! Cards of banks are in `oxiflipper-emv`. Only the lists of names for them are here, with the other [`lists`] that are
//! too long for the firmware.
//!
//! What a card means was found out by many people, whose names are in `NOTICE`.

#![no_std]
#![forbid(unsafe_code)]

#[macro_use]
mod codes;

mod bits;
pub mod calypso;
mod date;
pub mod desfire;
pub mod felica;
mod known;
pub mod lists;
pub mod st25tb;
pub mod type4;
pub mod ultralight;
mod value;

pub use date::{Date, Moment, Time};
pub use known::{Known, Memory};
pub use value::{Currency, Money, Number};
