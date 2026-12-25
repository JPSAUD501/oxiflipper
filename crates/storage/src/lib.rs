// SPDX-License-Identifier: GPL-3.0-only

//! The files of the SD card, and the card itself.
//!
//! [`Storage`] has the files, over anything that is [`Blocks`]. It reads and writes FAT12, FAT16, FAT32 and exFAT.
//! [`sd::Card`] is an SD card over SPI, as [`Blocks`].
//!
//! Dropping any call at any point leaves the card as if the call was done or was never made. What it left halfway
//! is completed or given back by the next call, so nobody has to do anything about it. When the power goes it is
//! the same, except that clusters which were being taken can stay marked as in use, which costs space and no file.
//!
//! A path has its folders separated by `/`, and starts at the root of the card.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod blocks;
mod cache;
mod entry;
mod file;
mod folder;
mod format;
mod names;
mod plan;
mod save;
pub mod sd;
mod shape;
mod stamp;
mod storage;
mod table;

pub use blocks::{BLOCK, Block, Blocks, Fault};
pub use file::File;
pub use names::{LONGEST_NAME, Name};
pub use save::Save;
pub use shape::System;
pub use stamp::Stamp;
pub use storage::{Entry, Info, Place, Space, Storage};

/// Why something could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no card, or it stopped answering. [`Storage::mount`] starts again.
    Gone,
    /// The card says that it could not read or write a block.
    Damaged,
    /// The card has no file system that we know.
    Unknown,
    /// What the card says about its files makes no sense.
    Corrupt,
    Full,
    /// The folder has as many files as it can have. The root of a small card has the lowest limit.
    FolderFull,
    BadName,
    NotFound,
    Exists,
    NotAFolder,
    IsAFolder,
    NotEmpty,
    /// It cannot be changed, because it says that it is only for reading.
    Protected,
    /// A folder cannot go into itself.
    Inside,
    /// Longer than a file can be on this card.
    TooLarge,
    /// The file is not where it was when it was opened: it was renamed or deleted, or the card is another one.
    Changed,
}

impl From<Fault> for Error {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Gone => Self::Gone,
            Fault::Damaged => Self::Damaged,
        }
    }
}
