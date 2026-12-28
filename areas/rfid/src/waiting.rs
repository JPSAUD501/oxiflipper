// SPDX-License-Identifier: GPL-3.0-only

//! The card that was read or typed and not saved. It waits on the first screen until it is saved, another one takes its
//! place or the person lets it go. A file keeps it for when the area closes or the device turns off.

use oxiflipper_rfid::{Card, t5577::Password};
use oxiflipper_ui::{Ending, Stays};

use crate::Work;

/// What there is to save.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Draft {
    pub card: Card,
    pub password: Password,
}

#[derive(Default, Stays)]
pub(crate) struct Waiting {
    now: Option<Draft>,
    /// Whether one of the person that waits already stays, as this one is of a program, which has it.
    gives_way: bool,
    file: File,
}

/// What the file says.
#[derive(Clone, Copy, Default, Stays)]
enum File {
    /// Nobody looked yet, or a save may have changed it.
    #[default]
    Unknown,
    Says(Option<Draft>),
    /// There is no SD card, or it does not work. The next card is another try.
    Fails,
}

impl Waiting {
    /// One that a file has already.
    pub const fn kept(draft: Draft) -> Self {
        Self { now: Some(draft), gives_way: false, file: File::Says(Some(draft)) }
    }

    pub fn draft(&self) -> Option<Draft> {
        self.now
    }

    /// In the place of the one before.
    pub fn put(&mut self, draft: Draft, is_of_program: bool) {
        self.now = Some(draft);
        self.gives_way = is_of_program;
        if let File::Fails = self.file {
            self.file = File::Unknown;
        }
    }

    pub fn let_go(&mut self) {
        // Whatever the file says, it goes.
        self.file = File::Says(self.now.take());
    }

    /// This card has a file of its own now, and whoever wrote that let go of the one that keeps it here.
    pub fn is_saved(&mut self, card: &Card) {
        if self.now.is_some_and(|draft| draft.card == *card) {
            *self = Self::default();
        }
    }

    /// Whether it would be gone with the area.
    pub fn is_only_here(&self) -> bool {
        self.now.is_some() && !matches!(self.file, File::Says(said) if said == self.now)
    }

    /// What brings the file up to date. Only the first screen has to know what it says.
    pub fn work(&self, is_first: bool) -> Option<Work> {
        match self.file {
            File::Unknown if self.now.is_none() => is_first.then_some(Work::Waits),
            File::Unknown if self.gives_way => Some(Work::Waits),
            File::Says(said) if said == self.now => None,
            File::Fails => None,
            File::Unknown | File::Says(_) => Some(Work::Draft { draft: self.now }),
        }
    }

    /// The file says this.
    pub fn found(&mut self, draft: Draft) {
        *self = Self::kept(draft);
    }

    /// One of its works is over.
    pub fn is_over(&mut self, work: &Work, ending: Ending) {
        self.file = match (ending, work, self.file) {
            (Ending::Done, Work::Draft { draft }, _) => File::Says(*draft),
            (Ending::Done, _, File::Unknown) => File::Says(None),
            (Ending::Done, _, file) => file,
            (Ending::Failed(_) | Ending::Stopped, ..) => File::Fails,
        };
    }
}
