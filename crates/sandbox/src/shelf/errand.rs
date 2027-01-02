// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Language;
use oxiflipper_ports::{Card, Clock, Here, PlainFiles, mods::Trouble};
use oxiflipper_stays::Stays;

use super::{
    counter::{Counter, Item, Reply, What},
    grants::Grants,
    index::Index,
    make::Listing,
    ready::Ready,
};

/// All that is looked up of the mods and done with them while none is open.
pub struct Errand<'a> {
    pub(super) card: &'a dyn Card,
    pub(super) clock: &'a dyn Clock,
    pub(super) grants: &'a Grants<'a>,
    pub(super) index: &'a mut Index,
    pub(super) counter: &'a Counter,
    /// A screen asks for it, and not a program.
    pub(super) is_front: bool,
    pub(super) language: Language,
    /// For what the mods say about a card: the first of the list that was not asked yet.
    pub(super) from: u16,
    /// Where the one goes that is to open.
    pub(super) ready: &'a mut Option<Ready>,
}

/// What [the keeper](super::Keeper) only needs now and then, which whoever [has it](super::Machine) may bring then. It is
/// plain code, and takes some kilobytes of the stack that it stands on, so what does not run at the same time is a function
/// of its own there, and never one with the others.
pub enum Job<'a> {
    List(Listing<'a>),
    Errand(Errand<'a>),
}

impl Job<'_> {
    pub fn perform(self, here: &dyn Here) -> Result<Done, Trouble> {
        match self {
            Self::List(listing) => listing.make(here).map(Done::Listed),
            Self::Errand(errand) if errand.is_deed() => errand.work(here),
            Self::Errand(errand) => errand.look(here),
        }
    }
}

/// What comes of a [`Job`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Done {
    /// The counter has the answer.
    Answered,
    /// It is known which one is to open now.
    Ready,
    /// The list is made, with so many.
    Listed(u16),
    /// The list is of another state of the folder, which this tells from others. It is made first, and then somebody asks the
    /// same again.
    Unlisted([u8; 32]),
}

/// What everything in here needs to ask the card and the asker.
#[derive(Clone, Copy)]
pub(super) struct Desk<'a> {
    pub files: PlainFiles<'a>,
    pub counter: &'a Counter,
}

impl Desk<'_> {
    pub fn offer(self, item: Item) -> Result<Reply, Trouble> {
        self.files.here().wait(self.counter.offer(item)).map_err(|_| Trouble::Failed)
    }
}

impl Errand<'_> {
    /// Whoever has the code somewhere else brings that of [`work`](Self::work) for it, and that of [`look`](Self::look) for
    /// all others.
    pub fn is_deed(&self) -> bool {
        let looks = |what: &What| matches!(what, What::Folders | What::List { .. } | What::Open | What::Explain(_));
        self.counter.question().is_some_and(|question| !looks(&question.what))
    }
}
