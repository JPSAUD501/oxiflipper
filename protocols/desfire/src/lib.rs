// SPDX-License-Identifier: GPL-3.0-only

//! MIFARE DESFire: a card with applications, each with its own keys and files.
//!
//! [`Reading`] takes from a card all that it gives without a key, and [`Loading`] and [`Saved`] are its part of a `.nfc`
//! file. All of them share one [`Memory`], which is a stretch of bytes that whoever reads has to give. The card fills it
//! from the start, in the order of the file, and everything that is asked of it later is a look into the same bytes. So a
//! card of 8 KB is there once, and not a second time to be shown or saved.
//!
//! [`Memory::ROOM_8K`] is enough for any card of up to 8 KB. When a file does not fit, that file is left out and named as
//! such, and the reading goes on with the others.
//!
//! What a card keeps for whoever has a key is not a failure: [`Contents::NeedsKey`] says it of a file, and
//! [`Application::is_locked`] of an application. This crate has no key and opens nothing with one, as Momentum does not.
//! Nor does it write to these cards, and its emulated card has the number and nothing behind it: see [`NumberOnly`].

#![no_std]
#![forbid(unsafe_code)]

mod emulated;
mod facts;
mod file;
mod memory;
mod reading;

pub use emulated::NumberOnly;
pub use facts::{
    Application, Changes, Cipher, Contents, File, FileKind, Generation, KeySettings, Keys, Limits, Made, Records, Rights,
    Sharing, Storage, Version, Who,
};
pub use file::{Key, Loading, Saved};
pub use memory::{Command, Gap, Memory, Reason, Status};
pub use reading::Reading;
