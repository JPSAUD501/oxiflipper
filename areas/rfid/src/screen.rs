// SPDX-License-Identifier: GPL-3.0-only

//! What each screen needs, and the way back from it.

use oxiflipper_design::{Dial, Keyboard, Line, Scroll};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rfid::Card;
use oxiflipper_tags::{Broken, Copying, Doors, Hearing, Naming, Reader, Ready};
use oxiflipper_ui::{Choice, NewNames, Stays, Window};

use crate::{
    Home, Kind,
    card::{InHand, stem},
    work::{Half, Recording, Unlocked, What, Work},
};

/// What the screens are about.
#[derive(Clone, Stays)]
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

/// The code that shows a screen, does its work and takes its keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
#[repr(u8)]
pub(crate) enum Part {
    /// The first screen, the lists of tools, and a card that is read.
    Reading,
    /// One card is opened, used and shown.
    Keeping,
    Copying,
    Unlocking,
    /// The numbers that are typed, and the name.
    Typing,
    Recordings,
}

/// A screen that Back can lead to again. What is on it is made anew, but for the row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Place {
    Home(Home),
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
    /// The list of types, on this one.
    pub fn types(kind: Kind) -> Self {
        Self::Types(Kind::ALL.iter().position(|other| *other == kind).unwrap_or(0))
    }

    pub const fn part(self) -> Part {
        match self {
            Self::Home(_) | Self::Read | Self::Found(_) | Self::More(_) | Self::Doors(..) | Self::Types(_) => {
                Part::Reading
            }
            Self::Ready | Self::Details | Self::Edit(_) => Part::Keeping,
            Self::Locks | Self::CopyReady => Part::Copying,
            Self::UnlockReady => Part::Unlocking,
            Self::Naming | Self::Numbers(_) => Part::Typing,
            Self::Recordings(_) | Self::RecordReady | Self::Recording(_) => Part::Recordings,
        }
    }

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
#[derive(Clone, Copy, Stays)]
pub(crate) struct Way {
    places: [Place; Self::MOST],
    count: usize,
}

impl Way {
    const MOST: usize = 5;

    pub const START: Self = Self { places: [Place::Home(Home::Read); Self::MOST], count: 0 };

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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Purpose {
    /// The copy gets it.
    Lock,
    /// The blank has it already.
    Copy,
    Unlock,
}

/// What comes after a file is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Then {
    Open,
    /// A copy goes to the card that was just unlocked.
    Copy,
}

/// The recordings around the selected one. The rest is on the card.
#[derive(Clone, Stays)]
pub(crate) struct Recordings {
    /// 0 is the row that makes a new one.
    pub selected: usize,
    pub window: Window<Recording, 12>,
    /// The person did not wait for the rest.
    pub is_stopped: bool,
}

impl Recordings {
    pub const ROOM: u16 = Window::<Recording, 12>::ROOM;

    pub const fn on_row(selected: usize) -> Self {
        Self { selected, window: Window::new(), is_stopped: false }
    }

    /// The first one that has to come, while one that can be in sight is not here.
    pub fn wants(&self) -> Option<u16> {
        self.window.wants(self.selected.saturating_sub(1)).filter(|_| !self.is_stopped)
    }

    pub fn select(&mut self, selected: usize) {
        (self.selected, self.is_stopped) = (selected, false);
    }

    pub fn rows(&self) -> usize {
        1 + usize::from(self.window.count().unwrap_or(0))
    }
}

#[derive(Clone, Stays)]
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
    /// Digits of base 16.
    Bytes {
        keyboard: Keyboard,
        /// The number that they are, or all that the card says.
        of: Option<usize>,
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
        /// As they were when it began, because the work is no longer the same with other ones.
        names: NewNames,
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
        /// Where it went wrong.
        part: Part,
    },
    /// A paired program does one of the writes, sends or reads that have no screen of the person's own. It shows that it
    /// is acting, and Back stops it. `done` is once the work is over, while the program reads the result.
    Running {
        work: Work,
        done: bool,
    },
    /// The table of card kinds from this one on, for a program. The work is over at once, and then the program reads it.
    Kinds {
        from: u32,
        is_over: bool,
    },
}

impl Screen {
    /// The parts meet where a person pauses: they pick a row of a menu, or are about to hold another card to the back.
    pub fn part(&self, hand: &Hand) -> Part {
        match self {
            Self::At(place) => place.part(),
            Self::Broken { part, .. } => *part,
            Self::Running { work, .. } => match work {
                Work::Copy { .. } => Part::Copying,
                Work::Unlock { .. } => Part::Unlocking,
                Work::Save { .. } | Work::Edit { .. } => Part::Typing,
                Work::Record { .. } | Work::Send { .. } | Work::Analyze { .. } => Part::Recordings,
                _ => Part::Keeping,
            },
            Self::Opening { then: Then::Open } => match hand {
                Hand::File(path) if Recording::of(path.as_str()).is_some() => Part::Recordings,
                _ => Part::Keeping,
            },
            Self::Read { .. } | Self::Ways { .. } | Self::Kinds { .. } => Part::Reading,
            Self::Use { .. } | Self::Details { .. } => Part::Keeping,
            Self::Password { purpose: Purpose::Unlock, .. }
            | Self::UnlockReady { .. }
            | Self::Unlocking { .. }
            | Self::Unlocked(_) => Part::Unlocking,
            Self::Opening { then: Then::Copy }
            | Self::Locks { .. }
            | Self::Password { .. }
            | Self::CopyReady { .. }
            | Self::Copying { .. } => Part::Copying,
            Self::Naming { .. }
            | Self::Saved { .. }
            | Self::Numbers { .. }
            | Self::Dial { .. }
            | Self::Bytes { .. } => Part::Typing,
            Self::Recordings(_)
            | Self::Record { .. }
            | Self::Recorded { .. }
            | Self::Sending { .. }
            | Self::Analyzing
            | Self::NoCard => Part::Recordings,
        }
    }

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
            | Self::Kinds { .. } => return None,
        })
    }
}
