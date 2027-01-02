// SPDX-License-Identifier: GPL-3.0-only

//! The files of the SD card, and the card itself.
//!
//! [`Volume`] has the files, over anything that is [`Blocks`]. It reads and writes FAT12, FAT16, FAT32 and exFAT.
//! [`sd::Card`] is an SD card over SPI, as [`Blocks`].
//!
//! There is one door, [`Volume::act`], and an [`Act`] is one thing to do. It comes back when the card is done. For whoever
//! has something else to do while the card works there is [`Storage`], where each of them is a future, and [`Blocks::run`]
//! says how the others go on meanwhile.
//!
//! Stopping any act at any point leaves the card as if it was done or was never made. What it left halfway is completed or
//! given back by the next one, so nobody has to do anything about it. The last of them is [`Act::Unmount`].
//!
//! When the power goes, or the card is pulled out or mounted again without that, it is the same for the files, but
//! clusters that were being taken or freed can stay marked as in use, which costs space. For a few changes, mostly
//! giving a file another name, this takes a hidden file in the root. On a card that is too full for it, or that has
//! something else with its name, those are refused.
//!
//! A path has its folders separated by `/`, and starts at the root of the card.
//!
//! Inside, these hold:
//!
//! - A function gives `None` when it failed, and the reason is in the volume. Only the door says it.
//! - What an act finds stays in the volume, and is not handed around.
//! - What is changed waits in the cache until it is flushed, so a cluster, an entry or a letter is changed by itself.
//! - A function reads all that it needs before it changes anything, so nothing can stop it in the middle.
//! - The block that keeps a change whole is the plan itself.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod blocks;
mod cache;
mod door;
mod draft;
mod file;
mod folder;
mod format;
mod names;
mod numbers;
mod plan;
pub mod sd;
mod stamp;
mod storage;
mod table;
mod volume;

pub use blocks::{BLOCK, Block, Blocks, Fault};
pub use draft::{LONGEST_DRAFT, is_draft};
pub use file::File;
pub use format::{Blank, Format};
pub use names::{LONGEST_NAME, Name, split_path};
pub use stamp::Stamp;
pub use storage::{Save, Storage};
pub use volume::{Act, Entry, Info, Place, Space, System, Volume};

use oxiflipper_stays::Stays;

/// Why something could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Stays)]
pub enum Error {
    /// No card is mounted, or it stopped answering. [`Storage::mount`] starts again.
    Gone,
    /// The card says that it could not read or write a block.
    Damaged,
    /// The card has no file system that we know.
    Unknown,
    /// What the card says about its files makes no sense.
    Corrupt,
    /// There is no room on the card, for this or for the hidden file that keeps a change whole. A small card of
    /// FAT12 can also say it of a file or folder that cannot grow into the clusters that are free.
    Full,
    /// The folder has as many files as it can have. The root of a small card has the lowest limit, and when that is
    /// where the hidden file finds no room, this can come from a change in any folder.
    FolderFull,
    BadName,
    NotFound,
    /// Something has that name already.
    Exists,
    /// The change needs the hidden file, and the `OXIFLIP.LOG` in the root is not one that it can use: someone else put
    /// it there, or the card no longer reads or writes its block. It then shows like any other file. No file can be
    /// saved under that name, but it can always be deleted, and then this works again.
    NoLog,
    NotAFolder,
    IsAFolder,
    NotEmpty,
    /// It cannot be changed, because it says that it is only for reading.
    Protected,
    /// Nothing on the card can be changed, because the card says that it is only for reading. All of it can be read.
    Locked,
    /// A folder cannot go into itself.
    Inside,
    /// Longer than a file can be on this card.
    TooLarge,
    /// The file is not where it was when it was opened: it was renamed or deleted, or the card is another one.
    Changed,
    /// Somebody else [holds](Storage::hold) this file, had the card for too long, which only who lends a [`Storage`] to
    /// several says, or is making it ready with [`Storage::start_format`]. It can be asked again.
    InUse,
    /// A part is done, and the same call goes on from there. Only a [`Storage`] that works [in pieces](Storage::in_pieces)
    /// says this, and whoever lends it asks again, so nobody else ever hears it. A [`plain`] call that was
    /// [stopped](Fault::Stopped) gives it too, to nobody.
    Unfinished,
}

impl From<Fault> for Error {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Gone => Self::Gone,
            Fault::Damaged => Self::Damaged,
            Fault::Stopped => Self::Unfinished,
        }
    }
}
