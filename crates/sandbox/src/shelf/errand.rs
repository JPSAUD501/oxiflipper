// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Language;
use oxiflipper_ports::{Card, Clock, Here, PlainFiles, mods::Trouble};
use oxiflipper_stays::Stays;

use super::{
    counter::{Counter, Item, Reply, What},
    grants::Grants,
    index::Index,
    ready::Ready,
};

/// All that is looked up of the mods and done with them while none is open. Nothing else needs the code for it, so whoever
/// [has the keeper](super::Machine) may bring that when somebody asks. It is plain code, and takes some kilobytes of the stack
/// that it stands on.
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

/// What comes of an [`Errand`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Done {
    /// The counter has the answer.
    Answered,
    /// It is known which one is to open now.
    Ready,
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
        !matches!(self.counter.question().what, What::Folders | What::List { .. } | What::Open | What::Explain(_))
    }

    pub fn perform(self, here: &dyn Here) -> Result<Done, Trouble> {
        if self.is_deed() { self.work(here) } else { self.look(here) }
    }
}
