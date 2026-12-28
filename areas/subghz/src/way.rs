// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Action;
use oxiflipper_ports::codes::Key;
use oxiflipper_ui::Stays;

use crate::{
    Asked, Brand, Counter, List, ListEdit, Model, Part, Stage,
    lessons::{Course, Lesson},
};

/// The screens from the first one that opened to the one that the person sees. Back goes one of them back.
#[derive(Stays)]
pub(crate) struct Way {
    places: [Place; Way::MOST],
    /// At least one.
    count: usize,
}

/// A screen, and how the person left it.
#[derive(Clone, Copy, Debug, Stays)]
pub(crate) struct Place {
    pub screen: Screen,
    /// Which row is selected, where it has any.
    pub row: u8,
    pub sent: Sent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Sent {
    Nothing,
    /// The key is down.
    Now(Key),
    /// The key is up, and a recording goes on to its end.
    ToItsEnd,
    Done,
}

impl Sent {
    pub(crate) const fn is_going(self) -> bool {
        matches!(self, Self::Now(_) | Self::ToItsEnd)
    }
}

/// What a screen is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum About {
    /// The signal that was chosen in a list.
    Heard,
    /// The one with a path.
    File,
    /// The recording that has no name yet.
    Draft,
    /// The remote that is being made. There is nothing to read about it.
    New,
}

/// What a frequency is chosen for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum For {
    Listening,
    /// Where a new listening begins.
    Begin,
    List(List),
}

impl For {
    /// A touch that takes a frequency for this. The file of the person changes with it, unless it is to listen there.
    pub fn taken_by(self, action: Action<'_>) -> Action<'_> {
        match self {
            Self::Listening => action,
            Self::Begin | Self::List(_) => action.commits(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Screen {
    Signals,
    Listen {
        is_on: bool,
    },
    /// Whether what nobody saved may go for another list.
    NewList,
    Found,
    Removed,

    Names(About),
    TypeName(About),
    Saving(About),
    Saved,

    /// The makers of new remotes, and the kinds that one of them has.
    Makers,
    Kinds(Brand),
    /// What this maker needs is not on the card.
    NoKeys,
    Numbers,
    TypeNumber(Part),
    /// It is saved, and its receiver does not know it yet.
    Made(Model),
    /// What the person has, of what the receiver learns a remote with.
    Teaches(Course),
    /// The old remote may be lost with this way.
    TeachWarning(Lesson),
    Teach(Stage),
    /// The last step was done, and only the person knows whether the gate moved.
    Worked(Stage),
    Taught,
    DidNotWork(Stage),

    /// A gate, or a recording: its file says which.
    Gate,
    Buttons,
    Details(About),
    Edit(About),
    Counter,
    Moves,
    Move(u8),
    TypeCounter,
    /// The number that was typed is far from the one that the receiver knows.
    FarAhead,
    Changing(Counter),
    /// Nothing about it is on the card yet, or it does not open.
    Broken,
    Fault,

    Record,
    Recorded,
    More,
    RecordOptions,
    Decode {
        is_on: bool,
    },

    Folder,

    /// Looks for a frequency, or shows the one that was found.
    Analyzer {
        is_on: bool,
    },
    /// The frequencies that were found before.
    Others,
    FinderOptions,

    Repeater {
        is_on: bool,
    },
    RepeaterOptions,
    /// What the repeater sent again.
    Repeated,

    /// How far it is to where it was heard.
    Position(About),
    /// Both places, as they are written down.
    Places(About),

    Options,
    Ignore,
    Frequency(For),
    AllFrequencies(For),
    TypeFrequency(For),
    Reset,
    Radio,
    Region,
    Bands,
    Allow {
        is_wider: bool,
    },
    Lists,
    Own(List),
    /// One of them.
    OwnFrequency(List, u32),
    ChangingLists(ListEdit),
    RemovedFrequency(List, u32),

    Refused,
    Problem,

    /// A program asked for it.
    Asked(Asked),
    Done(Asked),
}

impl Screen {
    /// What a key of this screen sends.
    pub(crate) const fn sends(self) -> About {
        match self {
            Self::Gate | Self::Buttons | Self::Folder | Self::Teach(_) => About::File,
            Self::Recorded => About::Draft,
            _ => About::Heard,
        }
    }

    /// What a screen is about, when it is about one of the signals.
    pub(crate) const fn about(self) -> Option<About> {
        match self {
            Self::Found | Self::Removed => Some(About::Heard),
            Self::Names(about)
            | Self::TypeName(about)
            | Self::Details(about)
            | Self::Edit(about)
            | Self::Position(about)
            | Self::Places(about) => Some(about),
            Self::Gate
            | Self::Teach(_)
            | Self::Worked(_)
            | Self::Taught
            | Self::DidNotWork(_)
            | Self::Buttons
            | Self::Counter
            | Self::Moves
            | Self::Move(_)
            | Self::TypeCounter
            | Self::FarAhead => Some(About::File),
            Self::Recorded | Self::More => Some(About::Draft),
            Self::Numbers | Self::TypeNumber(_) | Self::NoKeys => Some(About::New),
            _ => None,
        }
    }
}

impl Place {
    pub const fn new(screen: Screen) -> Self {
        Self { screen, row: 0, sent: Sent::Nothing }
    }

    pub const fn on_row(self, row: usize) -> Self {
        Self { row: row as u8, ..self }
    }

    pub const fn sending(self) -> Self {
        Self { sent: Sent::Now(Key::Ok), ..self }
    }
}

impl Way {
    const MOST: usize = 12;

    pub const fn new(first: Place) -> Self {
        Self { places: [first; Self::MOST], count: 1 }
    }

    pub const fn top(&self) -> &Place {
        &self.places[self.count - 1]
    }

    pub const fn top_mut(&mut self) -> &mut Place {
        &mut self.places[self.count - 1]
    }

    /// From the one that the person sees to the first.
    pub fn back(&self) -> impl Iterator<Item = &Place> {
        self.places[..self.count].iter().rev()
    }

    pub fn back_mut(&mut self) -> impl Iterator<Item = &mut Place> {
        self.places[..self.count].iter_mut().rev()
    }

    /// Without room the first one is forgotten, and Back leaves from the one after it.
    pub fn push(&mut self, place: Place) {
        if self.count == Self::MOST {
            self.places.rotate_left(1);
        } else {
            self.count += 1;
        }
        *self.top_mut() = place;
    }

    pub const fn replace(&mut self, screen: Screen) {
        *self.top_mut() = Place::new(screen);
    }

    /// Whether nothing is under the one that the person sees.
    pub const fn is_first(&self) -> bool {
        self.count == 1
    }

    /// Whether there is one to go back to.
    pub const fn pop(&mut self) -> bool {
        let is_there = self.count > 1;
        if is_there {
            self.count -= 1;
        }
        is_there
    }

    /// Goes back to the last one of these. Without one it stays where it is.
    pub fn pop_to(&mut self, is_it: impl Fn(Screen) -> bool) -> bool {
        let place = self.places[..self.count].iter().rposition(|place| is_it(place.screen));
        if let Some(place) = place {
            self.count = place + 1;
        }
        place.is_some()
    }
}
