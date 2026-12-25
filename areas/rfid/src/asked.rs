// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks for, and what it gets. The work is the same as for a key, and so is the code that does it:
//! `ask` opens the area in the state that shows the one operation, so `work` begins it at once, and `gives` reads the
//! result off that state once the work is over.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, TagFactsResult, TagReadResult, TagReadTechnology, TagReadWay,
    TagUseResult,
};
use oxiflipper_rfid::{Card as Badge, Demodulation, Protocol};
use oxiflipper_tags::{Hearing, Reader};
use oxiflipper_ui::Area as _;

use crate::{
    Hand, InHand, Listen, Rfid, What,
    card::wrong,
    screen::{Screen, Then},
};

impl Rfid {
    /// Builds the area in the state that shows the one operation, so [`work`](oxiflipper_ui::Area::work) begins it.
    pub(crate) fn asked(request: &Request<'_>) -> Result<Self, ProblemCode> {
        let mut area = Self::for_request(request)?;
        area.asked = request.operation();
        Ok(area)
    }

    fn for_request(request: &Request<'_>) -> Result<Self, ProblemCode> {
        match request {
            // Another technology, or whichever is there, is for another area to answer.
            Request::TagRead(read) if read.technology == TagReadTechnology::Rfid => {
                let listen = match read.way {
                    TagReadWay::AnyWay => Listen::Turns,
                    TagReadWay::Most => Listen::Only(Demodulation::Ask),
                    TagReadWay::Indala => Listen::Only(Demodulation::Psk),
                };
                Ok(Self { listen, ..Self::new(Hand::Nothing, Screen::Read { hearing: Hearing::Nothing }) })
            }
            Request::TagFacts(facts) => Ok(Self::opening(card_path(facts.path)?, Then::Open)),
            Request::TagUse(use_it) => {
                let (hand, what) = subject(use_it.path, use_it.kind, use_it.number)?;
                let ends_after = use_it.seconds.saturating_mul(1000);
                let screen = Screen::Use { what, reader: Reader::Unknown, ends_after };
                Ok(Self { hand, ..Self::new(Hand::Nothing, screen) })
            }
            _ => Err(ProblemCode::Unsupported),
        }
    }

    /// What the last work gave, by the operation that was asked for.
    pub(crate) fn gives(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagRead) => self.read_result().map_or(JobFound::Unknown, JobFound::TagRead),
            Some(Operation::TagFacts) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagFacts),
            Some(Operation::TagUse) => JobFound::TagUse(TagUseResult { asked: 0 }),
            _ => JobFound::Unknown,
        }
    }

    fn read_result(&self) -> Option<TagReadResult<'_>> {
        let card = &self.hand.card()?.card;
        Some(TagReadResult {
            technology: TagReadTechnology::Rfid,
            kind: card.protocol().name(),
            id: self.id.as_str(),
            read: 1,
            total: 1,
            missing: &[],
            is_wrong: wrong(card).is_some(),
            count: 1,
        })
    }

    fn facts_result(&self) -> Option<TagFactsResult<'_>> {
        let hand = self.hand.card()?;
        let card = &hand.card;
        let (check, right_check) = match card.checks().checksum {
            Some(sum) => (u32::from(sum.found), u32::from(sum.right)),
            None => (0, 0),
        };
        Some(TagFactsResult {
            path: hand.path.as_ref().map_or("", Line::as_str),
            technology: TagReadTechnology::Rfid,
            kind: card.protocol().name(),
            maker: card.protocol().manufacturer().unwrap_or(""),
            number: card.data(),
            is_wrong: wrong(card).is_some(),
            check,
            right_check,
            memory: 0,
            revision: 0,
        })
    }

    /// Keeps the number of a card that was read, so an agent that asked `tag.read` gets its id.
    pub(crate) fn remember_id(&mut self, card: &Badge) {
        self.id = hex(card.data());
    }
}

/// The card of a kind and its bytes, or why it is not one.
fn card_of(kind: &str, number: &[u8]) -> Result<Badge, ProblemCode> {
    let protocol = Protocol::named(kind).ok_or(ProblemCode::Unsupported)?;
    Badge::new(protocol, number).ok_or(ProblemCode::Invalid)
}

/// What the device is to be for a reader: a saved file, or a card that was said by its kind and bytes.
fn subject(path: &str, kind: &str, number: &[u8]) -> Result<(Hand, What), ProblemCode> {
    if path.is_empty() {
        let card = card_of(kind, number)?;
        return Ok((Hand::Card(InHand::new(card)), What::Card(card)));
    }
    let path = card_path(path)?;
    Ok((Hand::File(path.clone()), What::File(path)))
}

/// A path that this area opens. A file of another area is UNSUPPORTED, so the shell asks the next area; only a path that
/// is of this area and wrong is INVALID.
fn card_path(path: &str) -> Result<Line, ProblemCode> {
    if !Rfid::CARD.opens(path) {
        return Err(ProblemCode::Unsupported);
    }
    Line::whole(path).ok_or(ProblemCode::Invalid)
}

/// "04A1B2C3" of some bytes.
fn hex(bytes: &[u8]) -> Text<24> {
    use core::fmt::Write as _;
    let mut text = Text::default();
    for byte in bytes {
        let _ = write!(text, "{byte:02X}");
    }
    text
}
