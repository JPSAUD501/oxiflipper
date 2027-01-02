// SPDX-License-Identifier: GPL-3.0-only

//! What was deleted on the SD card and can come back, and what is done to a folder with all that is in it. It has no
//! screens: the list of files, an agent and whatever else deletes something of the person's come here.
//!
//! Paths are as a person and a program write them: "/ext/nfc/card.nfc".
//!
//! The trash is the hidden folder [`FOLDER`] on the same card. Each thing has a folder of its own there, with a number
//! for a name, and beside it a record that says where it was: `12/gate.sub` and `12-4096.txt`. So two things with the
//! same name are no trouble, and to put one there is a new name and no copy. The size is in the name of the record, so
//! one look at the folder says how much there is.

#![no_std]
#![forbid(unsafe_code)]

mod archive;
mod copy;
mod folders;
pub mod plain;
mod tar;
mod trash;

pub use archive::{archive_end, is_packed, unpacked_size};
pub use copy::{Between, End, Over, Watch, copy, has_something, merge, move_over, move_to, pack, unpack};
pub use folders::{
    Measured, Seen, Walk, clear, family, find_free, is_in, is_same, is_taken, join, make_way, measure, split,
};
pub use trash::{Back, FOLDER, Kept, MOST, Put, Totals, Who, empty, page, put, read, remove, restore, room, totals};
