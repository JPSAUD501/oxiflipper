// SPDX-License-Identifier: GPL-3.0-only

//! What each screen needs, and the way back from it.

use oxiflipper_design::{Dial, Keyboard, Line, Scroll};
use oxiflipper_protocol::oxi::{ProblemCode, RfidKindsResultKind, RfidKindsResultNumber};
use oxiflipper_rfid::Card;
use oxiflipper_tags::{Broken, Copying, Doors, Hearing, Naming, Reader, Ready};

use crate::{
    card::{InHand, stem},
    work::{Half, Recording, Unlocked, What, Work},
};

/// One page of the table of card kinds, for a program that asked for `rfid.kinds`. The numbers of the kinds on the page
/// come one after the other, and each kind says how many are its own.
#[derive(Clone)]
pub(crate) struct KindsPage {
    pub from: u32,
    pub total: u32,
    pub kinds: [RfidKindsResultKind<'static>; Self::KINDS],
    pub kinds_len: usize,
    pub numbers: [RfidKindsResultNumber<'static>; Self::NUMBERS],
    pub numbers_len: usize,
    /// The work is over, so the result is there to read.
    pub done: bool,
}

impl KindsPage {
    pub const KINDS: usize = 4;
    pub const NUMBERS: usize = 16;

    pub fn kinds(&self) -> &[RfidKindsResultKind<'static>] {
        self.kinds.get(..self.kinds_len).unwrap_or_default()
    }

    pub fn numbers(&self) -> &[RfidKindsResultNumber<'static>] {
        self.numbers.get(..self.numbers_len).unwrap_or_default()
    }
}

/// What the screens are about.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub(crate) enum Hand {
    Nothing,
    /// A file that nobody read yet.
    File(Line),
    Card(InHand),
    Recording(Recording),
}

impl Hand {
    pub fn card(&self) -> Option<&InHand> {
        if let Self::Card(card) = self { Some(card) } else { None }
    }

    pub fn recording(&self) -> Option<&Recording> {
        if let Self::Recording(recording) = self { Some(recording) } else { None }
    }

    pub fn name(&self) -> Line {
        match self {
            Self::Nothing => Line::default(),
            Self::File(path) => Line::of(stem(path.as_str())),
            Self::Card(card) => card.name(),
            Self::Recording(recording) => Line::of(stem(recording.path.as_str())),
        }
    }
}

/// A screen that Back can lead to again. What is on it is made anew, but for the row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Home(usize),
    Read,
    Found(usize),
    /// The menu of what was read.
    More(usize),
    Naming,
    Ready,
    Details,
    /// The menu of a file.
    Edit(usize),
    Locks,
    CopyReady,
    Numbers(usize),
    Doors(Doors, usize),
    Types(usize),
    UnlockReady,
    Recordings(usize),
    RecordReady,
    Recording(usize),
}

impl Place {
    /// Whether it is about one thing, which may be gone.
    pub const fn is_of_thing(self) -> bool {
        matches!(
            self,
            Self::Found(_)
                | Self::More(_)
                | Self::Naming
                | Self::Ready
                | Self::Details
                | Self::Edit(_)
                | Self::Locks
                | Self::CopyReady
                | Self::Recording(_)
        )
    }
}

/// The screens under the one that is on, the last one first to come back. When there are more, the way gets shorter
/// from its start.
#[derive(Clone, Copy)]
pub(crate) struct Way {
    places: [Place; Self::MOST],
    count: usize,
}

impl Way {
    const MOST: usize = 5;

    pub const START: Self = Self { places: [Place::Home(0); Self::MOST], count: 0 };

    pub fn push(&mut self, place: Place) {
        if self.count == Self::MOST {
            self.places.rotate_left(1);
            self.count -= 1;
        }
        self.places[self.count] = place;
        self.count += 1;
    }

    pub fn pop(&mut self) -> Option<Place> {
        self.count = self.count.checked_sub(1)?;
        Some(self.places[self.count])
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Takes away the last ones for as long as they are like this.
    pub fn cut(&mut self, is_over: impl Fn(Place) -> bool) {
        while self.count > 0 && is_over(self.places[self.count - 1]) {
            self.count -= 1;
        }
    }
}

/// What a password that is typed is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Purpose {
    /// The copy gets it.
    Lock,
    /// The blank has it already.
    Copy,
    Unlock,
}

/// What comes after a file is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Then {
    Open,
    /// A copy goes to the card that was just unlocked.
    Copy,
}

/// The recordings around the selected one. The rest is on the card.
#[derive(Clone)]
pub(crate) struct Recordings {
    /// 0 is the row that makes a new one.
    pub selected: usize,
    /// Nobody knows before the folder was read.
    pub count: Option<usize>,
    /// Whether some of the rows are still to come.
    pub is_asking: bool,
    rows: [Option<(usize, Recording)>; Self::ROWS],
}

impl Recordings {
    /// More than any way to hold the device shows at once.
    pub const ROWS: usize = 9;

    pub fn on_row(selected: usize) -> Self {
        Self { selected, count: None, is_asking: true, rows: [const { None }; Self::ROWS] }
    }

    /// The first one that is needed now.
    pub fn first(&self) -> usize {
        let last = self.count.unwrap_or(usize::MAX).saturating_sub(Self::ROWS);
        self.selected.saturating_sub(1 + Self::ROWS / 2).min(last)
    }

    pub fn put(&mut self, at: usize, recording: Recording) {
        self.rows[at % Self::ROWS] = Some((at, recording));
    }

    pub fn get(&self, at: usize) -> Option<&Recording> {
        self.rows[at % Self::ROWS].as_ref().filter(|(other, _)| *other == at).map(|(_, recording)| recording)
    }

    pub fn select(&mut self, selected: usize) {
        self.selected = selected;
        let end = (self.first() + Self::ROWS).min(self.count.unwrap_or(0));
        self.is_asking |= (self.first()..end).any(|at| self.get(at).is_none());
    }

    pub fn rows(&self) -> usize {
        1 + self.count.unwrap_or(0)
    }
}

#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the rows in")]
pub(crate) enum Screen {
    /// All of it is in the place.
    At(Place),
    Read {
        hearing: Hearing,
    },
    Ways {
        selected: usize,
    },
    Naming {
        naming: Naming,
        /// Whether the names were looked for.
        is_known: bool,
        saving: Option<Line>,
    },
    Saved {
        name: Line,
        problem: Option<ProblemCode>,
    },
    Opening {
        then: Then,
    },
    Use {
        what: What,
        reader: Reader,
        /// After so many milliseconds it ends by itself. 0 is for never.
        ends_after: u32,
    },
    Details {
        scroll: Scroll,
        /// Whether the name of a country may still come.
        is_asking: bool,
    },
    Locks {
        selected: usize,
        /// The device makes one that nobody knows.
        offered: Option<u32>,
    },
    Password {
        keyboard: Keyboard,
        purpose: Purpose,
        /// The person read that copiers know it.
        is_warned: bool,
    },
    CopyReady {
        ready: Ready,
        heard: Option<Card>,
        is_looking: bool,
    },
    Copying {
        copying: Copying,
        there: Option<Card>,
    },
    Numbers {
        selected: usize,
        is_saving: bool,
    },
    Dial {
        dial: Dial,
        at: usize,
    },
    Bytes {
        keyboard: Keyboard,
    },
    UnlockReady {
        heard: Option<Card>,
        is_looking: bool,
    },
    Unlocking {
        there: Option<Card>,
        last: Option<u32>,
        done: u32,
        total: u32,
    },
    Unlocked(Unlocked),
    Recordings(Recordings),
    /// How much of both halves there is, from 0 to 100.
    Record {
        percent: u8,
    },
    Recorded {
        problem: Option<ProblemCode>,
    },
    Sending {
        half: Half,
        skips: bool,
    },
    Analyzing,
    /// No card is known in the recording.
    NoCard,
    Broken {
        broken: Broken,
        details: Option<Scroll>,
    },
    /// A paired program does one of the writes, sends or reads that have no screen of the person's own. It shows that it
    /// is acting, and Back stops it. `done` is once the work is over, while the program reads the result.
    Running {
        work: Work,
        done: bool,
    },
    /// The table of card kinds, for a program. It is ready at once.
    Kinds(KindsPage),
}

impl Screen {
    /// Where Back leads to when something comes over this. None for what only goes on once.
    pub fn place(&self) -> Option<Place> {
        Some(match self {
            Self::At(place) => *place,
            Self::Read { .. } => Place::Read,
            Self::Naming { .. } => Place::Naming,
            Self::Details { .. } => Place::Details,
            Self::Locks { .. } => Place::Locks,
            Self::CopyReady { .. } => Place::CopyReady,
            Self::Numbers { selected, .. } => Place::Numbers(*selected),
            Self::UnlockReady { .. } => Place::UnlockReady,
            Self::Recordings(recordings) => Place::Recordings(recordings.selected),
            Self::Ways { .. }
            | Self::Saved { .. }
            | Self::Opening { .. }
            | Self::Use { .. }
            | Self::Password { .. }
            | Self::Copying { .. }
            | Self::Dial { .. }
            | Self::Bytes { .. }
            | Self::Unlocking { .. }
            | Self::Unlocked(_)
            | Self::Record { .. }
            | Self::Recorded { .. }
            | Self::Sending { .. }
            | Self::Analyzing
            | Self::NoCard
            | Self::Broken { .. }
            | Self::Running { .. }
            | Self::Kinds(_) => return None,
        })
    }
}
