// SPDX-License-Identifier: GPL-3.0-only

mod ask;
mod desk;
mod files;
mod image;
mod path;
mod plain;

use core::task::{Context, Poll};

use oxiflipper_storage::{Error, File};

pub use ask::{Ask, Found, Listed, Opening, Waiting};
pub use desk::{Desk, DeskOf, ROOM, Sheet, refuse_late, serve};
pub use files::{Files, Saving, Slot};
pub use image::{Disk, Image, ImageSlot, Images, close_image, open_image, serve_image};
pub use path::{Folder, Path};
pub use plain::{Missed, PlainFiles, PlainSaving, ask, but};

/// The way to the files of the card. A job uses it through [`Files`].
///
/// The card has one owner, because the display shares its bus and because only one change at a time keeps it whole. So
/// this is a question to that owner, and its answer.
pub trait Card {
    /// Asks, and is ready when the answer is on the question. Until then it is called again with the same one. A file that
    /// it opened goes to `opened`.
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>, opened: Option<&mut File>) -> Poll<Result<(), Error>>;

    /// Nobody waits for the answer anymore, and nobody finishes the file that was being saved. What was asked was done
    /// or is not done at all.
    fn give_up(&self);
}
