// SPDX-License-Identifier: GPL-3.0-only

//! The text format that the Flipper's files share, from a remote to a card: a key, a colon and a value on each line, and
//! comments that start with `#`.
//!
//! Nothing here opens a file or waits for one. A [`Reader`] is given the text in pieces of any size and gives back the
//! lines, a [`Writer`] turns lines into pieces of text, and a save is a list of [`Piece`]s. So whoever has the file does
//! the waiting, and no file has to fit in memory.
//!
//! A few files of the Flipper are not text but a value of its memory: [`Saved`] is for those.

#![no_std]
#![forbid(unsafe_code)]

mod decimal;
mod error;
mod header;
mod reader;
mod save;
mod saved;
mod value;
mod writer;

pub use decimal::Decimal;
pub use error::{Error, Fault};
pub use header::{Header, Kind, header};
pub use reader::{Field, Part, Place, Reader, parts};
pub use save::{Change, Piece, Update};
pub use saved::{SAVED_HEADER, Saved, SavedFault, saved_header};
pub use value::{List, Value, hex_byte};
pub use writer::{Data, Items, Key, Line, Writer, write_hex};
