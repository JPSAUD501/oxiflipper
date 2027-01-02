// SPDX-License-Identifier: GPL-3.0-only

//! What works with the card have in common: where a path leads, why one ends before its time, and how it tells what it found.

use core::future::poll_fn;

use oxiflipper_app::Tell;
use oxiflipper_ports::{Folder, Missed, Path, Stand, Stopped};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;
use oxiflipper_ui::Ending;

use super::standing::Paused;
use crate::work::Found;

pub const fn problem(error: Error) -> ProblemCode {
    match error {
        Error::Gone => ProblemCode::NoCard,
        Error::Damaged | Error::Unknown | Error::Corrupt => ProblemCode::CardUnreadable,
        Error::Full => ProblemCode::Full,
        Error::FolderFull => ProblemCode::FolderFull,
        Error::Protected | Error::Locked => ProblemCode::CardLocked,
        Error::NoLog => ProblemCode::InTheWay,
        Error::NotFound | Error::NotAFolder => ProblemCode::NotFound,
        Error::Exists => ProblemCode::Exists,
        Error::Changed => ProblemCode::Changed,
        Error::TooLarge => ProblemCode::TooLong,
        Error::InUse | Error::Unfinished => ProblemCode::Busy,
        Error::BadName | Error::IsAFolder | Error::NotEmpty | Error::Inside => ProblemCode::Invalid,
    }
}

/// Why a work comes to its end before it is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Halt {
    Stopped,
    Problem(ProblemCode),
}

impl From<Stopped> for Halt {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

impl From<ProblemCode> for Halt {
    fn from(code: ProblemCode) -> Self {
        Self::Problem(code)
    }
}

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Self::Problem(problem(error))
    }
}

impl From<Missed> for Halt {
    fn from(missed: Missed) -> Self {
        match missed {
            Missed::Stopped => Self::Stopped,
            Missed::Card(error) => error.into(),
        }
    }
}

impl From<Halt> for Ending {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Stopped => Self::Stopped,
            Halt::Problem(code) => Self::Failed(code),
        }
    }
}

/// Where a job tells what it finds out. It waits until there is room for that.
#[derive(Clone, Copy)]
pub struct Says<'s> {
    pub tell: &'s Tell<'s, Found>,
    pub here: Stand<'s>,
}

impl Says<'_> {
    /// Tells this, where it is: a fact is large, and is not copied for that. Nothing is left of it there.
    pub fn told(self, found: &mut Option<Found>) -> Result<(), Stopped> {
        self.here.wait(poll_fn(|cx| self.tell.poll_fact(cx, found)))
    }

    #[inline(never)]
    pub fn fact(self, found: Found) -> Result<(), Stopped> {
        self.told(&mut Some(found))
    }

    // These are told by functions that much else is done from: the fact is not on the stack of those then.

    /// This script is paused, so nothing else can be done.
    #[inline(never)]
    pub fn is_paused(self, Paused { path, hears_back }: Paused) -> Result<(), Stopped> {
        self.told(&mut Some(Found::Paused { path, hears_back }))
    }

    #[inline(never)]
    pub fn ends(self, line: u32, has_printed: bool) -> Result<(), Stopped> {
        self.told(&mut Some(Found::Ended { line, has_printed }))
    }

    #[inline(never)]
    pub fn hears_back(self) -> Result<(), Stopped> {
        self.told(&mut Some(Found::HearsBack))
    }

    #[inline(never)]
    pub fn text(self, text: &str) -> Result<(), Stopped> {
        self.told(&mut Some(Found::Text(crate::work::Piece::of(text))))
    }

    #[inline(never)]
    pub fn text_ends(self, from: u32, whole: u32) -> Result<(), Stopped> {
        self.told(&mut Some(Found::TextEnds { from, whole }))
    }
}

/// A path as a script and a person write it.
pub fn on_card(path: &str) -> Result<Path<'_>, Error> {
    if path == "/ext" {
        return Ok(Folder::CARD.itself());
    }
    let rest = ["/ext/", "/any/"].into_iter().find_map(|root| path.strip_prefix(root));
    Folder::CARD.path(rest.ok_or(Error::NotFound)?)
}
