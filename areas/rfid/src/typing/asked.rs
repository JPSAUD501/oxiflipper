// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: a card in a file.

use oxiflipper_protocol::oxi::{JobFound, Operation};

use crate::Rfid;

impl Rfid {
    pub(super) fn gives_typing(&self) -> JobFound<'_> {
        match self.asked {
            // Only once it is truly saved, so a save that was refused gives nothing.
            Some(Operation::TagSave) if self.is_saved() => {
                self.facts_result().map_or(JobFound::Unknown, JobFound::TagSave)
            }
            Some(Operation::TagEdit) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagEdit),
            _ => JobFound::Unknown,
        }
    }
}
