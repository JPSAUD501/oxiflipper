// SPDX-License-Identifier: GPL-3.0-only

//! Between a key and the screen that it opens, while the code of that screen comes from the card.

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_stays::Stays;

use crate::{
    area::{Answer, Returned, Route},
    memory::PartId,
};

/// What waits for code that is on its way. The memory answered [`Loads::Waits`](crate::Loads::Waits), and
/// [`Shell::arrived`](crate::Shell::arrived) ends this.
///
/// - Nothing goes on meanwhile, and no key does anything but Back. Whoever asked stays open under it, and its picture
///   stays on the display.
/// - What the key allowed is kept by the shell, with the time at which it did.
/// - A program hears [`ProblemCode::Busy`], and whoever has its request asks for the same again once the part is there.
#[derive(Stays)]
pub struct Loading {
    pub part: PartId,
    /// Why it did not come. A screen that is without its code then waits for OK, which tries again, or for Back.
    pub failed: Option<ProblemCode>,
    pub(crate) what: What,
}

#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the route in")]
pub(crate) enum What {
    /// It opens over the area that is on. With `came` it is one that folded: it opens again on the way back, and then hears
    /// that.
    Opens { route: Route, came: Option<Came> },
    /// The area that is on goes on with other code: its next screen is in another part, or it was under another area that
    /// needed the memory, and hears what came of that. `is_back` is whether Back was pressed meanwhile. It goes to the
    /// screen once that is there, because only the screen knows what is before it.
    GoesOn { came: Option<Came>, is_back: bool },
    /// The next screen did not come, and the person goes back from it. This is the part that led there, which knows what is
    /// before.
    TurnsBack,
    /// A program asked for it.
    Asked,
}

/// A [`Returned`] that is kept: the one place where an [`Answer`] waits for whoever asked.
#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the path in")]
pub(crate) enum Came {
    Left,
    Answer(Answer),
    NotOpened(ProblemCode),
}

impl Came {
    pub fn of(returned: Returned<'_>) -> Self {
        match returned {
            Returned::Left => Self::Left,
            Returned::Answer(answer) => Self::Answer(answer.clone()),
            Returned::NotOpened(code) => Self::NotOpened(code),
        }
    }

    pub const fn returned(&self) -> Returned<'_> {
        match self {
            Self::Left => Returned::Left,
            Self::Answer(answer) => Returned::Answer(answer),
            Self::NotOpened(code) => Returned::NotOpened(*code),
        }
    }
}

impl Loading {
    pub(crate) const fn new(part: PartId, what: What) -> Self {
        Self { part, failed: None, what }
    }

    /// Whether the area that is on has no code, so that nothing but the last picture says where the person is.
    pub(crate) const fn is_blank(&self) -> bool {
        matches!(self.what, What::GoesOn { .. } | What::TurnsBack)
    }
}
