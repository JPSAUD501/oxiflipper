// SPDX-License-Identifier: GPL-3.0-only

//! What a screen wants done and cannot do itself, because it knows no hardware, and what lets it be done.

use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_stays::Stays;

use oxiflipper_app::Needs;

use crate::beside::Beside;

/// What a screen wants done, as a value that says all of it: which file, which button. Whoever runs it needs nothing
/// else from the screen. Two that are equal are the same work, so a change that should start it again is a part of it.
pub trait Work: Clone + PartialEq {
    /// The strongest thing it does. Above [`Effect::Listens`] it only begins with a [`Permit`].
    fn effect(&self) -> Effect;

    /// What it is called while it goes on, for whoever asks the device what it does: "infrared.send".
    fn name(&self) -> &str;

    /// The parts of the device that it uses while it goes on. The jobs of the device take turns by this, so each area says it
    /// in a `match` with an arm for every work, and a new one cannot be forgotten.
    fn needs(&self) -> Needs;

    /// Whether the work that goes on as this one can become `next` without beginning again: another speed, another
    /// frequency, an answer that it waits for, a pause. Whoever does it gets the new value with
    /// [`Shell::change`](crate::Shell::change). What `next` says that happens once has a number in it, so that the same
    /// answer twice is two.
    fn becomes(&self, _next: &Self) -> bool {
        false
    }

    /// Whether the yes to it is for all that it sends until it is over, whatever its screens show in the meantime. Only for
    /// a work whose page said all of that before it began, as the one of a script does. Back, the lock and whatever comes
    /// over it end it as they end any other.
    fn has_one_yes(&self) -> bool {
        false
    }
}

/// Whether what is wanted now is what goes on. It may be another value of the same work, and is never a stronger one.
pub(crate) fn is_same<W: Work>(goes_on: &W, now: &W) -> bool {
    goes_on == now || now.effect() <= goes_on.effect() && goes_on.becomes(now)
}

/// For an area that never needs any.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum NoWork {}

impl Work for NoWork {
    fn effect(&self) -> Effect {
        match *self {}
    }

    fn name(&self) -> &'static str {
        match *self {}
    }

    fn needs(&self) -> Needs {
        match *self {}
    }
}

/// Who did it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// With a key of the device.
    Person,
    /// A program that the person paired.
    Agent,
}

/// What a program calls itself.
pub type Program = Text<32>;

/// It lets one work send, erase or write. Whatever does one of these takes a reference to it, so that nothing can by
/// mistake.
///
/// Only the shell makes one, from a key whose picture said so or from a paired program, and it cannot be copied. It
/// moves into the work and is gone with it.
#[derive(PartialEq, Eq, Debug)]
#[must_use = "without it the work can do nothing"]
pub struct Permit {
    by: By,
    effect: Effect,
    who: Program,
}

impl Permit {
    /// `who` is the program that acted last. It only counts when one asked for this.
    pub(crate) fn new(by: By, effect: Effect, who: &Program) -> Self {
        Self { by, effect, who: if by == By::Agent { who.clone() } else { Program::default() } }
    }

    /// For the record of what was done.
    pub const fn by(&self) -> By {
        self.by
    }

    /// The name of the program that asked for it, which is empty for one that never said it. There is none when the person
    /// did it.
    pub fn program(&self) -> Option<&Program> {
        (self.by == By::Agent).then_some(&self.who)
    }

    /// What it is for, and nothing else.
    pub const fn effect(&self) -> Effect {
        self.effect
    }
}

impl oxiflipper_ports::Permit for Permit {}

pub(crate) fn needs_permit(work: &impl Work) -> bool {
    work.effect() > Effect::Listens
}

/// Something to begin now: see [`Shell::order`](crate::Shell::order).
#[derive(Debug)]
pub struct Order<W> {
    /// The number of the job, by which the shell, the link and whoever does it know it. Two works that are equal are two
    /// jobs.
    pub number: u32,
    pub work: W,
    /// Who asked for it, also when it begins again after something was over its screen.
    pub by: By,
    /// There is none for what only reads or listens.
    pub permit: Option<Permit>,
    /// Whose it is, for [`System::lend`](crate::System::lend). What is of no open area has no room: see [`Beside::lasts`] and
    /// [`Beside::Asked`].
    pub place: Place,
    /// It goes on beside the one in front, as this. There is none for the work of the screen.
    pub beside: Option<Beside>,
}

/// Where an open area is, and which time that something opened there it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Place {
    pub at: usize,
    /// It is never 0 for an area that is open over the first screen.
    pub opening: u32,
}

impl Place {
    /// How many there can be at once, with the first screen.
    pub const MOST: usize = 4;

    /// Where it is in a list with one thing for each of them, the first screen first.
    pub(crate) const fn index(self) -> usize {
        if self.opening == 0 { 0 } else { self.at + 1 }
    }
}

/// What a work says while it goes on, and at its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Told<F> {
    Progress {
        done: u32,
        /// 0 while nobody knows.
        total: u32,
    },
    /// One of the things it is there to find. There may be more.
    Found(F),
    /// The last thing it says.
    Over(Ending),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Ending {
    Done,
    /// Nobody wanted it any more.
    Stopped,
    Failed(ProblemCode),
}

/// Of a work that only says what went wrong. Whoever stopped it knows that it did.
impl From<Result<(), ProblemCode>> for Ending {
    fn from(done: Result<(), ProblemCode>) -> Self {
        done.map_or_else(Self::Failed, |()| Self::Done)
    }
}

impl<F> Told<F> {
    pub const fn as_ref(&self) -> Told<&F> {
        match self {
            Self::Progress { done, total } => Told::Progress { done: *done, total: *total },
            Self::Found(what) => Told::Found(what),
            Self::Over(ending) => Told::Over(*ending),
        }
    }

    pub const fn as_mut(&mut self) -> Told<&mut F> {
        match self {
            Self::Progress { done, total } => Told::Progress { done: *done, total: *total },
            Self::Found(what) => Told::Found(what),
            Self::Over(ending) => Told::Over(*ending),
        }
    }

    pub fn map<G>(self, found: impl FnOnce(F) -> G) -> Told<G> {
        match self {
            Self::Progress { done, total } => Told::Progress { done, total },
            Self::Found(what) => Told::Found(found(what)),
            Self::Over(ending) => Told::Over(ending),
        }
    }

    /// The same for a kind of work that finds something else. There is none when this is not one of its finds.
    pub fn of<G>(self, found: impl FnOnce(F) -> Option<G>) -> Option<Told<G>> {
        Some(match self {
            Self::Progress { done, total } => Told::Progress { done, total },
            Self::Found(what) => Told::Found(found(what)?),
            Self::Over(ending) => Told::Over(ending),
        })
    }
}
