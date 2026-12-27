// SPDX-License-Identifier: GPL-3.0-only

//! What the resident part needs to know: the first 32 KB of the flash, which no update of ours erases. It starts the
//! firmware, or the updater that is on the card, or waits as the recovery.
//!
//! - [`Page`] is the only name for a place in the flash, and there is none for a place that is not ours.
//! - [`Journal`] keeps what was being done, through a loss of power at any write.
//! - [`start`] says what to start.
//! - [`Disk`] reads a card, in a tenth of the space that `crates/storage` takes, because it cannot write.
//! - [`Package`] is the description of an update, and [`Program`] what every program of ours has at its end.
//!
//! It knows no hardware. `firmware/rescue` gives it that, and `crates/update` does the update with it.

#![no_std]
#![forbid(unsafe_code)]

mod boot;
mod disk;
mod find;
mod flash;
mod journal;
mod package;
mod program;
mod text;
mod wait;

pub use oxiflipper_hash::Crc32 as Crc;

pub use boot::{Mode, Notes, Seen, Start, start};
pub use disk::{Disk, Folder, Node, Trouble};
pub use find::{find_updater, on_card};
pub use flash::{Flash, NotWritten, PAGE, PIECES, Page, Piece, Torn, Vectors};
pub use journal::{Journal, Path, State};
pub use package::{Options, Package, PackageReader, Radio, Unread};
pub use program::{Marked, Program};
pub use text::{Digits, Text};
pub use wait::finish;

/// The file in the root of the card that says which package to install. Upstream has the same one.
pub const POINTER: &str = ".fupdate";
/// Where packages are, on the card.
pub const PACKAGES: &str = "update";
/// The description of a package.
pub const DESCRIPTION: &str = "update.fuf";
/// Where the last updater left itself on the card, for a package that has none of ours.
pub const SPARE: &str = "update/.updater";
/// The most that an updater can have. Upstream starts ours too, and first takes as much memory in one piece.
pub const LARGEST_UPDATER: usize = 128 * 1024;
