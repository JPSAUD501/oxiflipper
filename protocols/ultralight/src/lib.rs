// SPDX-License-Identifier: GPL-3.0-only

//! MIFARE Ultralight and NTAG: the small cards in tickets, figures, filters and stickers.
//!
//! All are ISO14443-3A cards with pages of 4 bytes, and differ in how many there are and what guards them. A [`Card`] is
//! one in memory. It is as large as the largest of them, about 2,200 bytes, so there is one, and everything borrows it:
//!
//! - [`Reading`] fills it from a tag, and says what is missing.
//! - [`Writing`] brings a tag of the same model to what it says.
//! - [`OnePage`] reads or writes a single page, for whoever knows which.
//! - [`Emulated`] is the tag for a reader.
//! - [`Loading`] and [`save`](oxiflipper_nfc::file::save) take it from a file and back.
//!
//! What NXP's datasheets say and Momentum does not was not tried with a tag. It says so where it is.

#![no_std]
#![forbid(unsafe_code)]

mod blank;
mod card;
mod command;
pub mod des;
mod file;
mod keys;
mod link;
mod locks;
mod model;
mod one;
pub mod password;
mod reader;
mod tag;
mod writer;

pub use card::{Card, Limit, MOST_PAGES, Mirror, Page, Settings};
pub use file::{Key, Loading};
pub use keys::Keys;
pub use link::{Login, Secret};
pub use model::{Counters, Model, Place};
pub use one::{OnePage, Outcome, Write};
pub use reader::Reading;
pub use tag::Emulated;
pub use writer::Writing;
