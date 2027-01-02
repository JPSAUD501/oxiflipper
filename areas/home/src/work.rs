// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it. The rows of the lists are for both areas. What does it is in
//! [`look`](crate::look).

use oxiflipper_animations::{Piece, Play};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_shortcuts::{List, Waiting, find};
use oxiflipper_ui::{Needs, Stays, Target};

use crate::rows::Its;

/// What a path on the card begins with.
pub(crate) const CARD: &str = "/ext/";
/// What the first screen wants done.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Work {
    Rows(Look),
    /// What was read or heard and waits to be saved.
    Waits,
    /// The animations of the dolphin, for as long as it is on the screen. It is not for [`run`], but for
    /// [`play`](oxiflipper_animations::play), which waits for the clock and takes each new value.
    Play(Play),
    /// Whether the last update left something to tell, and nobody told it. Right after the first start, which says enough
    /// of one that went well, `is_first` is set.
    Untold {
        is_first: bool,
    },
    /// Takes away what was told.
    Sweep,
}

/// The rows of a list from this one on, and how many there are.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Look {
    List {
        list: List,
        from: usize,
    },
    /// What is saved, in the order of the names.
    Files(Part),
}

/// What was read or heard and waits to be saved, as far as anyone knows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Waits {
    pub all: [bool; Waiting::ALL.len()],
    pub is_read: bool,
}

impl Waits {
    /// Says whether others wait now.
    pub fn are(&mut self, all: [bool; Waiting::ALL.len()]) -> bool {
        self.is_read = true;
        core::mem::replace(&mut self.all, all) != all
    }

    pub fn looks_again(&mut self) {
        self.is_read = false;
    }
}

/// Things of the person that have a tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Shelf {
    Remotes,
    Cards,
}

/// Some of the files of a shelf, from about this one on.
#[derive(Clone, Debug, Stays)]
pub struct Part {
    pub shelf: Shelf,
    pub from: usize,
    /// It only counts at the start, so it makes no other value.
    pub edge: Edge,
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        (self.shelf, self.from) == (other.shelf, other.from)
    }
}

impl Eq for Part {}

/// Where a part of a long list begins. A name says it, because the files are in no order on the card.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum Edge {
    First,
    At(Side, Target),
    Last,
}

/// Where a part lies, seen from one row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Side {
    /// It begins with that one.
    From,
    After,
    Before,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Found {
    Row(Seen),
    /// Which of them wait, in the order of [`Waiting::ALL`].
    Waits([bool; Waiting::ALL.len()]),
    Piece(Piece),
    Untold(bool),
}

/// What a [`Look`] finds.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Seen {
    Row {
        /// Among those that are shown.
        index: usize,
        target: Target,
        is_there: bool,
    },
    /// It comes after the rows, because only the end of the list says it.
    Count(usize),
    /// Of the mod in this row. It comes last, and only of one that is there.
    Its { index: usize, its: Its },
}

impl From<Piece> for Found {
    fn from(piece: Piece) -> Self {
        Self::Piece(piece)
    }
}

impl oxiflipper_ui::Work for Work {
    /// What [`Self::Sweep`] takes away is only there for this, and nothing of the person's.
    fn effect(&self) -> Effect {
        Effect::Reads
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Rows(_) | Self::Waits | Self::Play(_) | Self::Untold { .. } | Self::Sweep => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Rows(Look::List { .. }) => "home.rows",
            Self::Rows(Look::Files(_)) => "home.files",
            Self::Waits => "home.waits",
            Self::Play(_) => "home.dolphin",
            Self::Untold { .. } => "home.untold",
            Self::Sweep => "home.sweep",
        }
    }

    fn becomes(&self, next: &Self) -> bool {
        matches!((self, next), (Self::Play(_), Self::Play(_)))
    }
}

/// A place of an area that is not in this device is no row.
pub fn is_shown(target: &Target, has: &dyn Fn(&str) -> bool) -> bool {
    match target {
        Target::Place(name) => find(name.as_str()).is_some_and(|place| has(place.screen)),
        _ => true,
    }
}
