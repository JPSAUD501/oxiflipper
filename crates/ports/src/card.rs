// SPDX-License-Identifier: GPL-3.0-only

mod desk;
mod files;
mod image;
mod path;
mod plain;

use core::ops::{ControlFlow, Range};
use core::task::{Context, Poll};

use oxiflipper_storage::{Error, File, Info, Place, Space, System};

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
    /// Asks, and gives the answer when it is there. Until then it is called again with the same question.
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Error>>;

    /// Nobody waits for the answer anymore, and nobody finishes the file that was being saved. What was asked was done
    /// or is not done at all.
    fn give_up(&self);
}

/// What is asked of the card. [`Files`] says what each of them is for.
pub enum Ask<'a> {
    Open(Path<'a>),
    Create(Path<'a>),
    Stat(Path<'a>),
    List { folder: Path<'a>, from: Place, each: &'a mut dyn FnMut(Listed<'_>) -> ControlFlow<()> },
    Read { file: &'a mut File, at: u64, room: usize, into: &'a mut dyn FnMut(&[u8]) },
    Write { file: &'a mut File, at: u64, fill: &'a mut dyn FnMut(&mut [u8]) -> usize },
    Shorten { file: &'a mut File, size: u64 },
    Lengthen { file: &'a mut File, size: u64 },
    MakeFolder(Path<'a>),
    Delete(Path<'a>),
    Rename { from: Path<'a>, to: Path<'a> },
    Replace { from: Path<'a>, to: Path<'a> },
    Save(Path<'a>),
    Append(&'a mut dyn FnMut(&mut [u8]) -> usize),
    Copy { file: &'a mut File, range: Range<u64> },
    Keep,
    Finish,
    Mount,
    Unmount,
    Space,
}

#[derive(Clone)]
pub enum Answer {
    Done,
    File(File),
    Info(Info),
    /// How many bytes were read.
    Count(usize),
    /// Where the list goes on.
    Next(Option<Place>),
    System(System),
    Space(Space),
}

/// What a folder has.
#[derive(Clone, Copy, Debug)]
pub struct Listed<'a> {
    pub name: &'a str,
    /// The name is longer than a path can be. This is its start, and it cannot be opened by it.
    pub is_cut: bool,
    pub info: Info,
    /// To start a list with this one.
    pub place: Place,
}
