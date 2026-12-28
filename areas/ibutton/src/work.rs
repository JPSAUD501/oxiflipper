// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Error, Fault};
use oxiflipper_ibutton::{Blank, Key, Protocol, Rom};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::{Needs, NewNames, Stays};

use crate::words::proposed;

/// A key, and where its memory is. That can be 8 KB, so no screen ever has it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum What {
    /// The file with this path has all of it.
    Saved(Line),
    New(New),
}

/// A key that is in no file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum New {
    /// It was read, and [`Shelf`](crate::Shelf) has its memory.
    Read(Key),
    /// Only its number is there, because somebody typed it or the check was wrong. Its memory is nothing but zeros.
    Bare(Key),
}

impl New {
    pub const fn key(self) -> Key {
        match self {
            Self::Read(key) | Self::Bare(key) => key,
        }
    }
}

/// Which of the keys that are on the pins at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Which {
    Any,
    /// The next one after this. It is the same one when there is no other.
    After(Rom),
    This(Rom),
}

/// A few bytes: a number as it was typed, or some of a memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Piece {
    bytes: [u8; Self::MOST],
    count: u8,
}

impl Piece {
    pub const MOST: usize = 32;
    pub(crate) const NOTHING: Self = Self { bytes: [0; Self::MOST], count: 0 };

    pub fn new(bytes: &[u8]) -> Option<Self> {
        let mut piece = Self { count: bytes.len() as u8, ..Self::NOTHING };
        piece.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(piece)
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.count.into()).unwrap_or_default()
    }
}

/// What becomes another one in a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Edit {
    /// It stays the same kind of key. A wrong check only gets in when it is meant.
    Number {
        bytes: Piece,
        as_typed: bool,
    },
    Memory {
        at: u32,
        piece: Piece,
    },
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one at a time, and no heap to put the paths in")]
pub enum Work {
    Read(Which),
    /// Says which key is on the pins, again whenever it is another one.
    Look,
    /// Lists all that are there, again and again for so many seconds. 0 is once, and none is until nobody wants it.
    Search {
        seconds: Option<u32>,
    },
    Open {
        path: Line,
    },
    /// Gives a part of the memory, and what the key is.
    Peek {
        what: What,
        from: u32,
    },
    /// Finds which of the names that are proposed for a new key are free.
    Names {
        names: NewNames,
        kind: Protocol,
    },
    /// As a new file. When the name is taken, it says which one is free, and uses that if it may.
    Save {
        what: What,
        path: Line,
        is_numbered: bool,
    },
    /// In its own file. 0 is any revision.
    Edit {
        path: Line,
        revision: u32,
        edit: Edit,
    },
    /// In the draft, so that it is not lost with the screen.
    Keep(New),
    /// Changes the memory of a key that is in no file.
    Put {
        new: New,
        at: u32,
        piece: Piece,
    },
    /// Is that key for a reader. 0 is until nobody wants it.
    Use {
        what: What,
        seconds: u32,
    },
    /// Writes the number over the key that has this one now, or over the first one that answers.
    Copy {
        what: What,
        over: Option<Rom>,
    },
    /// The same with the memory. It waits when that key is gone, and leaves any other as it is.
    CopyMemory {
        what: What,
        over: Option<Rom>,
    },
    /// Nothing. The list of the kinds is a part of the program.
    Kinds,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Read(_) | Self::Look | Self::Search { .. } => Effect::Listens,
            Self::Open { .. }
            | Self::Peek { .. }
            | Self::Names { .. }
            | Self::Keep(_)
            | Self::Put { .. }
            | Self::Kinds => Effect::Reads,
            Self::Save { .. } => Effect::Changes,
            Self::Edit { .. } => Effect::Replaces,
            Self::Use { .. } => Effect::Sends,
            Self::Copy { .. } | Self::CopyMemory { .. } => Effect::WritesTag,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Read(_)
            | Self::Look
            | Self::Search { .. }
            | Self::Use { .. }
            | Self::Copy { .. }
            | Self::CopyMemory { .. } => Needs::IBUTTON,
            Self::Open { .. }
            | Self::Peek { .. }
            | Self::Names { .. }
            | Self::Save { .. }
            | Self::Edit { .. }
            | Self::Keep(_)
            | Self::Put { .. }
            | Self::Kinds => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Read(_) => "ibutton.read",
            Self::Look => "ibutton.look",
            Self::Search { .. } => "ibutton.search",
            Self::Open { .. } => "ibutton.open",
            Self::Peek { .. } => "ibutton.peek",
            Self::Names { .. } => "ibutton.names",
            Self::Save { .. } => "ibutton.save",
            Self::Edit { .. } => "ibutton.edit",
            Self::Keep(_) => "ibutton.keep",
            Self::Put { .. } => "ibutton.put",
            Self::Use { .. } => "ibutton.use",
            Self::Copy { .. } => "ibutton.copy",
            Self::CopyMemory { .. } => "ibutton.copy_memory",
            Self::Kinds => "ibutton.kinds",
        }
    }
}

/// What is on the pins while nothing is read yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Seen {
    Nothing,
    /// A key began to say what it has.
    Reading,
    /// For a while there has been something that says nothing known.
    Something,
}

/// How a copy ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum End {
    /// The number was read back from this sort of blank.
    Copied(Blank),
    MemoryCopied,
    /// It had the number before, and nothing was written.
    Same,
    NoKey,
    /// It is not the key that was named, or another one came. That one was not written.
    Other,
    /// It has another sort of memory, or none.
    OtherKind,
    NoChange,
}

/// So many bytes of a memory are at a screen at once.
pub const WINDOW: usize = 256;

/// How many names are proposed: the one that is made for it, and some places.
pub const NAMES: usize = 5;

/// The names that no other key has, in the order of the rows.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Offered {
    /// What the key is, as the person wants new things to be called.
    pub made: Line,
    /// The number that each of the places gets. The first one is 1.
    pub numbers: [u16; NAMES - 1],
}

impl Offered {
    /// There is none for the row that opens the keyboard.
    pub fn name(&self, row: usize, names: NewNames) -> Option<Line> {
        let Some(at) = row.checked_sub(1) else { return Some(self.made.clone()) };
        proposed(at, *self.numbers.get(at)?, names.language())
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the rest in")]
pub enum Found {
    Seen(Seen),
    /// Pin 1 has no 5 V, or has them again. Most keys need none, and one that does looks like no key at all.
    Unfed(bool),
    /// All that can be read of it was read. It is this one of so many.
    Key {
        key: Key,
        at: u8,
        of: u8,
    },
    /// It says this again and again, and the check of it is wrong.
    Wrong(Rom),
    /// Whether the draft has the key as it is now. Without a card it has not.
    Kept(bool),
    /// The key on the pins is this one now.
    There(Option<Rom>),
    /// One in the list of all came, or went away.
    Device {
        rom: Rom,
        is_there: bool,
    },
    /// What a file has. The revision is another one whenever it has something else.
    Opened {
        key: Key,
        revision: u32,
    },
    /// What is wrong with a file that does not open.
    Broken(Wrong),
    /// Of the memory, from this place on. What is past its end is zeros.
    Bytes {
        from: u32,
        bytes: [u8; WINDOW],
    },
    /// For each name, the number that makes it free. 1 is the name as it is.
    Names(Offered),
    /// The name is taken, and this path is free.
    Taken(Line),
    /// The file has this now, under the name that was asked for or the one that is [`Taken`](Self::Taken).
    Saved {
        key: Key,
        revision: u32,
    },
    /// How often a reader asked for the number and got it, by now. While another key pulls the wire too, none does.
    Asked {
        times: u32,
        is_crowded: bool,
    },
    /// What the key that is about to be written says.
    Had(Rom),
    /// The key that is being written is away, and another one may be in its place.
    Away {
        is_other: bool,
    },
    Ended(End),
}

/// What is wrong with a file, and where. It is an [`Error`] that a screen can keep.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Wrong {
    pub line: u32,
    pub flaw: Flaw,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Flaw {
    OtherKind,
    OtherVersion(u32),
    /// The field with this key.
    Missing(Text<32>),
    Unknown,
    NotText,
    NotHex,
    NoSense,
    TooMuch,
    TooFew,
}

impl From<Error> for Wrong {
    fn from(Error { line, fault }: Error) -> Self {
        let flaw = match fault {
            Fault::OtherKind => Flaw::OtherKind,
            Fault::OtherVersion(version) => Flaw::OtherVersion(version),
            Fault::Missing(key) => Flaw::Missing(Text::of(key)),
            Fault::Unknown => Flaw::Unknown,
            Fault::NotText => Flaw::NotText,
            Fault::NotHex => Flaw::NotHex,
            Fault::NotNumber | Fault::NotSwitch | Fault::OutOfRange => Flaw::NoSense,
            Fault::TooLong | Fault::TooMany => Flaw::TooMuch,
            Fault::TooFew => Flaw::TooFew,
        };
        Self { line, flaw }
    }
}
