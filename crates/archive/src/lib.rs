// SPDX-License-Identifier: GPL-3.0-only

//! Archives, and what is packed. It opens no file and waits for none: whoever has the file gives its bytes, in pieces of
//! any size, and does with the answer what it wants to.
//!
//! - [`Archive`] reads a `.tar`, a `.tar.gz` or a `.ths`, as its name says. [`Tar`] is for one that is not packed, and
//!   needs no memory for that.
//! - [`header`], [`filling`] and [`END`] are what goes around the files of a new archive.
//! - [`Unpacker`] is for a file that is only packed, and [`Heatshrink`] for a stream of that kind, which can do with much
//!   less memory. Each gives the bytes in order. So to begin again is a new one, to go forward is to leave out what
//!   comes, and where it is is how much it gave.
//! - [`Zlib`] is for the rows of a PNG.
//! - [`squeeze`] and [`expand`] are for something small that is in memory whole, such as a picture.
//!
//! A name in an archive never leads out of the folder where the archive goes, and one that does makes it [`Damaged`].

#![no_std]
#![forbid(unsafe_code)]

mod gzip;
mod heatshrink;
mod inflate;
mod squeeze;
mod tar;
mod unpack;
mod zlib;

pub use heatshrink::{Heatshrink, Token, Tokens};
pub use squeeze::{Squeeze, expand, squeeze};
pub use tar::{END, Event, Tar, filling, header};
pub use unpack::{Archive, Unpacker, WINDOW};
pub use zlib::{Zlib, ZlibFault};

/// These are not the bytes that someone packed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Damaged;
