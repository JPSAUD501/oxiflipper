// SPDX-License-Identifier: GPL-3.0-only

//! What the screens of [`Mine`](super::Mine) want done, and what does it with the files of the card.

use oxiflipper_design::Text;
use oxiflipper_packs::Slides;
use oxiflipper_ports::{Files, apart, mods::Mods};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Language, Needs, Stays, card_code};

use crate::{
    crashes::{self, Fact},
    look::{rows, things},
    work::{Look, Seen},
};

use super::fresh::{self, Outcome, PART};

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Work {
    Rows(Look),
    /// What is in the last record of a problem.
    Record,
    /// Whether anything is saved, for the first start.
    Things,
    /// What the last update brought.
    Fresh(Language),
    /// One of the pictures that came with it.
    Slide(u8),
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Found {
    Row(Seen),
    Fact(Fact, Text<{ Fact::LONGEST }>),
    Things(bool),
    /// A part of a text or of a picture. What it is comes after all of them.
    Part {
        at: usize,
        bytes: [u8; PART],
    },
    Update {
        outcome: Outcome,
        /// Of the package: "Oxiflipper 1.3.0".
        name: Text<40>,
        /// How many bytes its words have.
        length: usize,
    },
    Slide {
        at: u8,
        slides: Slides,
    },
    BrokenSlide,
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        Effect::Reads
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Rows(_) | Self::Record | Self::Things | Self::Fresh(_) | Self::Slide(_) => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Rows(_) => "mine.rows",
            Self::Record => "mine.record",
            Self::Things => "mine.things",
            Self::Fresh(_) => "mine.fresh",
            Self::Slide(_) => "mine.slide",
        }
    }
}

/// As [`run`](crate::run) of home.
pub async fn run(
    files: &mut Files<'_>,
    mods: &mut Mods<'_>,
    work: &Work,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Found),
) -> Result<(), ProblemCode> {
    match work {
        Work::Rows(_) => run_rows(files, mods, work, has, tell).await,
        _ => run_once(files, work, tell).await,
    }
}

/// What the first part of the code wants.
pub async fn run_rows(
    files: &mut Files<'_>,
    mods: &mut Mods<'_>,
    work: &Work,
    has: &dyn Fn(&str) -> bool,
    tell: &mut dyn FnMut(Found),
) -> Result<(), ProblemCode> {
    let Work::Rows(look) = work else { return Err(ProblemCode::Unsupported) };
    rows(files, mods, look, has, &mut |seen| tell(Found::Row(seen))).await
}

/// What the part wants that tells each thing once.
pub async fn run_once(files: &mut Files<'_>, work: &Work, tell: &mut dyn FnMut(Found)) -> Result<(), ProblemCode> {
    // Each has the stack for itself, as in `run` of home.
    match work {
        Work::Rows(_) => return Err(ProblemCode::Unsupported),
        Work::Record => apart(|| record(files, tell)).await,
        Work::Things => {
            let found = &mut |has_some| tell(Found::Things(has_some));
            apart(|| things(files, found)).await
        }
        Work::Fresh(language) => apart(|| fresh::look(files, *language, tell)).await,
        Work::Slide(at) => apart(|| fresh::slide(files, *at, tell)).await,
    }
    .map_err(card_code)
}

/// The last one is the one of now.
async fn record(files: &mut Files<'_>, tell: &mut dyn FnMut(Found)) -> Result<(), Error> {
    let mut last = [crashes::Name::default()];
    if crashes::before(files, None, &mut last).await? == 0 {
        return Err(Error::NotFound);
    }
    crashes::read(files, last[0].as_str(), &mut |fact, value| tell(Found::Fact(fact, Text::of(value)))).await
}
