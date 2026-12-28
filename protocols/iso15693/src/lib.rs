// SPDX-License-Identifier: GPL-3.0-only

//! Tags of ISO15693, which are read from farther away than other cards: labels, library books, ski passes.
//!
//! A [`Card`] has the memory for all that is known of one, and it is there once. [`Reading`] fills it from a tag,
//! [`Writing`] puts it on another one, a [`Chip`] answers readers out of it, and [`Loading`] and
//! [`Saving`] take it out of a file and back. All of them borrow it. Whoever has the card says
//! how much memory it gets, and what a tag has beyond that is counted and not read.
//!
//! What the maker of a chip adds to the standard, such as the passwords of a SLIX, stands on top of this in a crate of
//! its own, through [`Maker`].
//!
//! The signal is made by the driver of the radio. An empty frame is the shortest thing that each side can say: from a
//! reader it is the end of a frame alone, which starts the next slot or lets a tag answer that has written something.

#![no_std]
#![forbid(unsafe_code)]

mod card;
mod chip;
mod choosing;
mod command;
mod everyone;
mod file;
mod losses;
mod reading;
mod writing;

pub use card::{Block, Card, LARGEST_BLOCK};
pub use chip::{Access, Chip, Maker, Reaction, Request, Search, To};
pub use choosing::{ANSWER, Choosing, Identity, Named};
pub use command::{Refusal, WRITTEN, answered, ask};
pub use everyone::Everyone;
pub use file::{Loading, Saving};
pub use losses::{Losses, Next};
pub use reading::Reading;
pub use writing::{Order, Orders, Outcome, Writing};

/// Finds a tag, and lets a dialog talk to it.
pub type Reader<D> = oxiflipper_nfc::Session<Choosing, D>;
