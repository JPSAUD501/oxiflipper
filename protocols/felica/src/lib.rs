// SPDX-License-Identifier: GPL-3.0-only

//! FeliCa cards. There are two kinds that a reader without the keys can learn something from.
//!
//! - A Standard is what Japan and Hong Kong travel and pay with. It has one or more systems, each with areas, and services
//!   in them. A service is a way to the blocks behind it, and some of them need no key. Those are the ones that can be
//!   read, and of the others only the number is known.
//! - A Lite has 28 blocks, and each of them is there for one purpose. Whoever knows its key can log in, prove what it
//!   wrote, and know that the card is genuine.
//!
//! A [`Card`] has the memory for all that is known of either, and it is there once. [`Reading`] fills it from a card,
//! [`Writing`] puts the data of a Lite on another one, a [`Chip`] answers readers out of it, and [`Loading`] and [`Saving`]
//! take it out of a file and back. All of them borrow it.
//!
//! The signal and the length of a frame are made by the driver of the radio, but the length is part of what a frame says
//! here, because the checksum counts it.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod chip;
mod choosing;
mod command;
mod des;
mod file;
mod identity;
mod lite;
mod login;
mod proof;
mod reading;
mod records;
mod writing;

pub use card::{Card, ROOM_OF_LITE};
pub use chip::Chip;
pub use choosing::Choosing;
pub use file::{Key, Loading, Saving};
pub use identity::{Family, Ic, Identity, Kind};
pub use lite::{Access, Block, LiteBlock, Permissions};
pub use login::{Login, Trust};
pub use proof::Proof;
pub use reading::Reading;
pub use records::{Area, Node, Purse, Service, Sort, StoredBlock, System};
pub use writing::{Outcome, Writing};

/// Finds a card, and lets a dialog talk to it.
pub type Reader<D> = oxiflipper_nfc::Session<Choosing, D>;
