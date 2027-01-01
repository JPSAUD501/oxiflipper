// SPDX-License-Identifier: GPL-3.0-only

//! Type 4 Tags: cards that take messages and have an application for phones, with a file that has an NDEF message in it.
//!
//! NTAG 4xx are such cards, and a MIFARE DESFire can be made one. All of a [`Tag`] but its message is about 200 bytes. The
//! message is in memory that whoever has the tag lends to it, and it is never there twice:
//!
//! - [`Reading`] fills it from a card, and says what is missing.
//! - [`Writing`] puts a message on a card, and makes the application first when a DESFire has none.
//! - [`Emulated`] is the card for a reader.
//! - [`Loading`] and [`save`](oxiflipper_nfc::file::save) take it from a file and back.
//!
//! What a message says is in `oxiflipper-ndef`.

#![no_std]
#![forbid(unsafe_code)]

mod commands;
mod container;
mod emulated;
mod file;
mod reader;
mod tag;
mod version;
mod writer;

pub use container::Container;
pub use emulated::{Emulated, Place};
pub use file::Loading;
pub use reader::Reading;
pub use tag::{Rest, Tag};
pub use version::{Chip, Program, Sizes, Version};
pub use writer::Writing;

/// Why a card is not read or written to the end, although it answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// It has no application for phones. It is no Type 4 Tag, or one that was never formatted.
    NoApplication,
    /// The application does not say where its message is.
    NoContainer,
    NoFile,
    /// It does not let everyone read, write or format it.
    Locked,
    /// The message is longer than the file on the card.
    TooLong,
    /// It said yes to everything, and has something else in it.
    NotWritten,
}
