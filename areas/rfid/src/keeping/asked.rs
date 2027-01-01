// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: what one card is.

use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request, TagUseResult};
use oxiflipper_ui::Wrong;

use crate::{
    Done, InHand, Rfid, What, Work,
    asked::{card_of, card_path},
    screen::{Hand, Screen, Then},
};

impl Rfid {
    /// Puts the area in the state that shows the one operation, so [`work`](oxiflipper_ui::Area::work) begins it.
    pub(crate) fn ask_keeping(&mut self, request: &Request<'_>) -> Result<(), Wrong> {
        match request {
            Request::TagFacts(_) if self.is_about_hand(request) => self.go_on_with(Work::Tell)?,
            Request::TagFacts(facts) => {
                self.begin_file(card_path(facts.path)?, Screen::Opening { then: Then::Open });
            }
            Request::TagUse(use_it) => {
                let (hand, what) = subject(use_it.path, use_it.kind, use_it.uid)?;
                let work = Work::Use { what, seconds: use_it.seconds.into() };
                self.hand = hand;
                self.run(work);
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        }
        Ok(())
    }

    /// What the last work gave, by the operation that was asked for.
    pub(crate) fn gives_keeping(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagFacts) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagFacts),
            Some(Operation::TagUse) => {
                let felt = if let Done::Used { felt } = self.done { felt } else { 0 };
                JobFound::TagUse(TagUseResult { is_crowded: false, asked: felt })
            }
            _ => JobFound::Unknown,
        }
    }
}

/// What the device is to be for a reader: a saved file, or a card that was said by its kind and bytes.
fn subject(path: &str, kind: &str, number: &[u8]) -> Result<(Hand, What), Wrong> {
    if path.is_empty() {
        let card = card_of(kind, number)?;
        return Ok((Hand::Card(InHand::new(card)), What::Card(card)));
    }
    let path = card_path(path)?;
    Ok((Hand::File(path.clone()), What::File(path)))
}
