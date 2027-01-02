// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done with the card, and what comes of it, as values.

use core::ops::Deref;

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::disk::{State, User};
use oxiflipper_protocol::oxi::{Effect, OnTaken};
use oxiflipper_storage::{Info, Stamp};
use oxiflipper_trash::{Kept, Measured};
use oxiflipper_ui::{Kinds, Needs, Stays, settings::Order};

use crate::{
    names::split_image,
    rows::{From, Rows, Window},
};

/// How many bytes of a file come at a time.
pub(crate) const PIECE: usize = 200;

/// The longest word that a search is for, in bytes.
pub(crate) const WORD: usize = 64;

/// How many bytes one answer to a program has for its rows, as the protocol says.
pub(crate) const ANSWER: usize = 400;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// Gives a [`Found::Window`], and then each [`Found::Row`] of it.
    List {
        folder: Line,
        from: From,
        show: Show,
    },
    /// The things in the trash around this row, the last one first.
    Trash {
        row: usize,
    },
    /// Gives each thing whose name has this in it. What it found is held for [`Work::FoundAgain`].
    Find {
        word: Text<WORD>,
        folder: Line,
        hidden: bool,
    },
    /// What the last search found and is still there.
    FoundAgain,
    /// A few rows for a program.
    Answer {
        about: About,
        from: u32,
    },
    /// A part of a file, from this byte on.
    Read {
        path: Line,
        from: u32,
        length: u32,
    },
    /// All that there is to know about something. What is in the trash has a number.
    Details {
        path: Line,
        id: Option<u32>,
    },
    /// What the question before something is deleted has to know.
    Weigh {
        path: Line,
    },

    MakeFolder {
        path: Line,
    },
    /// A disk image with nothing on it.
    MakeImage {
        path: Line,
        megabytes: u32,
    },
    /// The computer at the cable has this disk image until it is over.
    Lend {
        path: Line,
        is_read_only: bool,
    },
    /// Another name, another place, or both.
    Move {
        from: Line,
        to: Line,
        parts: Parts,
        on_taken: OnTaken,
        merges: bool,
    },
    Copy {
        from: Line,
        to: Line,
        parts: Parts,
        on_taken: OnTaken,
    },
    Unpack {
        from: Line,
        to: Line,
    },
    /// Into a new .tar archive.
    Pack {
        from: Line,
        to: Line,
    },
    ToTrash {
        path: Line,
        parts: Parts,
        favorite: Option<u32>,
    },
    Restore {
        id: u32,
    },
    Delete {
        path: Line,
        parts: Parts,
    },
    /// One thing in the trash, for good.
    Remove {
        id: u32,
    },
    Empty,
}

/// See [`Thing::parts`](oxiflipper_ui::Thing::parts).
pub type Parts = Kinds;

/// The same, as whoever moves the files wants them.
pub(crate) struct Ends<'a>([&'a str; 32], usize);

impl<'a> Ends<'a> {
    pub fn of(parts: &'a Parts) -> Self {
        let mut ends = Self([""; 32], 0);
        for (place, end) in ends.0.iter_mut().zip(parts.all()) {
            *place = end;
            ends.1 += 1;
        }
        ends
    }
}

impl<'a> Deref for Ends<'a> {
    type Target = [&'a str];

    fn deref(&self) -> &[&'a str] {
        &self.0[..self.1]
    }
}

/// Which things of a folder are in its list.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Show {
    pub order: Order,
    pub hidden: bool,
    /// Folders are always in it.
    pub files: Kinds,
    /// All but this one: a folder cannot go into itself, and an area leaves out a file that is nothing to pick.
    pub without: Line,
}

/// What a program asked for a list of.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum About {
    Find { word: Text<WORD>, folder: Line },
    Tree { folder: Line, depth: u32 },
    Trash,
}

impl Work {
    /// Whether whoever does it needs the window where a packed archive comes out.
    pub fn needs_window(&self) -> bool {
        matches!(self, Self::Unpack { from, .. } if oxiflipper_trash::is_packed(from.as_str()))
    }

    /// Whether it may open a disk image, by the names in its paths. An image takes 9 KB while it is open, so whoever does the
    /// work finds them only for one that says this.
    pub fn may_open_image(&self, held: &Held) -> bool {
        let is_in = |path: &Line| split_image(path.as_str()).is_some();
        match self {
            Self::List { folder: path, .. }
            | Self::Find { folder: path, .. }
            | Self::Answer { about: About::Find { folder: path, .. } | About::Tree { folder: path, .. }, .. }
            | Self::Read { path, .. }
            | Self::Details { path, .. }
            | Self::Weigh { path }
            | Self::MakeFolder { path }
            | Self::ToTrash { path, .. }
            | Self::Delete { path, .. } => is_in(path),
            Self::Move { from, to, .. }
            | Self::Copy { from, to, .. }
            | Self::Unpack { from, to }
            | Self::Pack { from, to } => is_in(from) || is_in(to),
            Self::FoundAgain => held.found.get(0).is_some_and(|row| split_image(row.name).is_some()),
            // The computer has the image as a file, and a new one is written as one.
            Self::Lend { .. }
            | Self::MakeImage { .. }
            | Self::Trash { .. }
            | Self::Answer { about: About::Trash, .. }
            | Self::Restore { .. }
            | Self::Remove { .. }
            | Self::Empty => false,
        }
    }
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::List { .. }
            | Self::Trash { .. }
            | Self::Find { .. }
            | Self::FoundAgain
            | Self::Answer { .. }
            | Self::Read { .. }
            | Self::Details { .. }
            | Self::Weigh { .. } => Effect::Reads,
            // What was deleted can come back, so to the trash is only another place.
            Self::MakeFolder { .. }
            | Self::MakeImage { .. }
            | Self::Lend { is_read_only: true, .. }
            | Self::Move { .. }
            | Self::Copy { .. }
            | Self::Unpack { .. }
            | Self::Pack { .. }
            | Self::ToTrash { .. }
            | Self::Restore { .. } => Effect::Changes,
            // A computer that has it can delete all that is in it.
            Self::Lend { .. } | Self::Delete { .. } | Self::Remove { .. } | Self::Empty => Effect::Replaces,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::List { .. }
            | Self::Trash { .. }
            | Self::Find { .. }
            | Self::FoundAgain
            | Self::Answer { .. }
            | Self::Read { .. }
            | Self::Details { .. }
            | Self::Weigh { .. }
            | Self::MakeFolder { .. }
            | Self::MakeImage { .. }
            | Self::Lend { .. }
            | Self::Move { .. }
            | Self::Copy { .. }
            | Self::Unpack { .. }
            | Self::Pack { .. }
            | Self::ToTrash { .. }
            | Self::Restore { .. }
            | Self::Delete { .. }
            | Self::Remove { .. }
            | Self::Empty => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::List { .. } => "files.list",
            Self::Trash { .. } => "files.trash",
            Self::Find { .. } | Self::FoundAgain => "files.find",
            Self::Answer { .. } => "files.answer",
            Self::Read { .. } => "files.read",
            Self::Details { .. } => "files.details",
            Self::Weigh { .. } => "files.weigh",
            Self::MakeFolder { .. } => "files.new_folder",
            Self::MakeImage { .. } => "files.new_disk",
            Self::Lend { .. } => "files.lend",
            Self::Move { .. } => "files.move",
            Self::Copy { .. } => "files.copy",
            Self::Unpack { .. } => "files.unpack",
            Self::Pack { .. } => "files.pack",
            Self::ToTrash { .. } => "files.to_trash",
            Self::Restore { .. } => "files.restore",
            Self::Delete { .. } | Self::Remove { .. } => "files.delete",
            Self::Empty => "files.empty_trash",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the paths in")]
pub enum Found {
    /// The rows that come are from this one on, of so many. `at` is where the place is that the work looked for.
    Window {
        first: usize,
        total: usize,
        at: usize,
    },
    /// Its name, or its path in what was found and in the trash.
    Row {
        name: Line,
        is_folder: bool,
        id: u32,
    },
    /// More was found than there is room for.
    More,
    /// How much there is in the trash.
    Trash {
        things: u32,
        bytes: u64,
    },
    /// One row for a program.
    Told {
        path: Line,
        when: Option<Stamp>,
        size: Size,
        id: u32,
    },
    /// Where a program goes on after the rows that it got.
    Next(u32),
    /// How long the file is.
    Length(u32),
    Bytes {
        at: u32,
        bytes: [u8; PIECE],
        count: u8,
    },
    Info(Info),
    /// How much there is in the folder until now.
    Measured(Measured),
    Md5([u8; 16]),
    Kept(Kept),
    Weighed {
        is_folder: bool,
        has_something: bool,
        fits_trash: bool,
    },
    /// The name is taken, and this path is free.
    Free(Line),
    /// Where it is now.
    Now {
        path: Line,
        is_folder: bool,
        favorite: Option<u32>,
    },
    /// Its number in the trash.
    Trashed(u32),
    /// So many bytes more are needed on the card.
    Missing(u64),
    /// How it is with what the computer has.
    Lent(State),
    /// Whoever has the cable, by the name that the person knows.
    Cable(User),
    /// How many got a number when two folders became one, or how many files are in an archive.
    Count(u32),
    /// The card is out in the middle of a job, which goes on when it is back. Then this is no.
    Waits(bool),
    /// What went for good, and how many things are still in the trash.
    Freed {
        bytes: u64,
        left: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Size {
    Folder,
    Bytes(u64),
    /// A thing in the trash without a record.
    Unknown,
}

/// What the works of this area keep.
#[derive(Default, Stays)]
pub struct Held {
    /// Of the list that was read last, and its folder.
    pub(crate) window: Window,
    pub(crate) folder: Line,
    /// What the last search found, to have it again on the way back from one of them.
    pub(crate) found: Rows,
}

/// One row of an answer to a program: see `FileRows` in the protocol.
pub(crate) fn told(path: &str, when: Option<Stamp>, size: Size, id: u32) -> Text<{ ANSWER }> {
    use core::fmt::Write as _;
    let mut row = Text::default();
    if id > 0 {
        let _ = write!(row, "{id} ");
    }
    let Stamp { year, month, day, hour, minute, .. } = when.unwrap_or(Stamp::EARLIEST);
    let _ = write!(row, "{year}-{month:02}-{day:02}T{hour:02}:{minute:02} ");
    let _ = match size {
        Size::Folder => write!(row, "folder {path}"),
        Size::Bytes(bytes) => write!(row, "{bytes} {path}"),
        Size::Unknown => write!(row, "? {path}"),
    };
    row
}
