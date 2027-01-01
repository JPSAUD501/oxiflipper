// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Card, Clock,
    mods::{Answer, Trouble},
};
use oxiflipper_stays::Stays;

use super::{
    counter::{Counter, Question},
    grants::Grants,
    index::Index,
    ready::Ready,
};

/// All that is looked up of the mods and done with them while none is open. Nothing else needs the code for it, so whoever
/// [has the keeper](super::Machine) may bring that when somebody asks.
pub struct Errand<'a> {
    pub(super) card: &'a dyn Card,
    pub(super) clock: &'a dyn Clock,
    pub(super) grants: &'a Grants<'a>,
    pub(super) index: &'a mut Index,
    pub(super) counter: &'a Counter,
    /// A screen asks for it, and not a program.
    pub(super) is_front: bool,
    pub(super) language: Language,
    pub(super) question: &'a Question,
    /// For what the mods say about a card: the first of the list that was not asked yet.
    pub(super) from: u16,
}

/// What comes of an [`Errand`].
#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum Done {
    Answer(Answer),
    /// This one is to open now.
    Ready(Ready),
    /// The list is of another state of the folder, which this tells from others. It is made first, and then somebody asks the
    /// same again.
    Unlisted([u8; 32]),
}

impl Errand<'_> {
    /// Whoever has the code somewhere else brings that of [`work`](Self::work) for it, and that of [`look`](Self::look) for
    /// all others.
    pub fn is_deed(&self) -> bool {
        matches!(self.question, Question::Deed(_))
    }

    pub async fn perform(self) -> Result<Done, Trouble> {
        if self.is_deed() { self.work().await } else { self.look().await }
    }
}
