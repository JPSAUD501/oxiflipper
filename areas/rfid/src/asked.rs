// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks for, and what it gets. A write, a send or a read with no screen of the person's own runs
//! on [`Screen::Running`], which shows that the device is acting; `ask` opens the area in the state that shows the one
//! operation, so `work` begins it at once, and `gives` reads the result off that state once the work is over.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, TagFactsResult, TagReadResult, TagReadTechnology, TagReadWay,
    TagUseResult,
};
use oxiflipper_rfid::{Card as Badge, Demodulation, Protocol};
use oxiflipper_tags::Hearing;
use oxiflipper_ui::Area as _;

use crate::{
    Done, Hand, InHand, Listen, Raw, Rfid, Saved, What, Work,
    card::wrong,
    job::revision,
    screen::{Place, Screen, Then},
};

impl Rfid {
    /// Whether it is about the card that was read, which is in no file yet.
    pub(crate) fn is_about_hand(&self, request: &Request<'_>) -> bool {
        let is_about_it = match request {
            Request::TagFacts(facts) => facts.path.is_empty(),
            Request::TagSave(save) => save.kind.is_empty() && save.uid.is_empty(),
            _ => false,
        };
        let is_read = matches!(self.asked, None | Some(Operation::TagRead | Operation::TagFacts | Operation::TagSave));
        is_about_it && is_read && self.waits()
    }

    /// Goes on with that card.
    pub(crate) fn go_on_with(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        let hand = self.hand.card().ok_or(ProblemCode::NotFound)?;
        let work = match request {
            Request::TagSave(save) => {
                let by = Saved::Program { numbered: save.is_numbered };
                Work::Save { name: stem_of(save.path)?, card: hand.card, password: hand.password, by }
            }
            _ => Work::Tell,
        };
        if matches!(
            self.screen,
            Screen::Naming { .. }
                | Screen::Password { .. }
                | Screen::Dial { .. }
                | Screen::Bytes { .. }
                | Screen::Numbers { .. }
        ) {
            return Err(ProblemCode::Busy);
        }
        self.way.cut(Place::is_of_thing);
        self.way.push(Place::Found(0));
        (self.asked, self.screen) = (request.operation(), Screen::Running { work, done: false });
        Ok(())
    }

    /// Puts the area in the state that shows the one operation, so [`work`](oxiflipper_ui::Area::work) begins it.
    pub(crate) fn ask_reading(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        match request {
            // Another technology, or whichever is there, is for another area to answer.
            Request::TagRead(read) if read.technology == TagReadTechnology::Rfid => {
                self.listen = match read.way {
                    TagReadWay::AnyWay => Listen::Turns,
                    TagReadWay::Most => Listen::Only(Demodulation::Ask),
                    TagReadWay::Indala => Listen::Only(Demodulation::Psk),
                };
                self.screen = Screen::Read { hearing: Hearing::Nothing };
            }
            Request::TagFacts(facts) => {
                self.begin_file(card_path(facts.path)?, Screen::Opening { then: Then::Open });
            }
            Request::TagUse(use_it) => {
                let (hand, what) = subject(use_it.path, use_it.kind, use_it.uid)?;
                let work = Work::Use { what, seconds: use_it.seconds.into() };
                self.hand = hand;
                self.run(work);
            }
            // It means the last one that was read, and none is here.
            Request::TagSave(save) if save.kind.is_empty() && save.uid.is_empty() => {
                stem_of(save.path)?;
                return Err(ProblemCode::NotFound);
            }
            Request::TagSave(save) => {
                let card = card_of(save.kind, save.uid)?;
                if !save.as_typed && wrong(&card).is_some() {
                    return Err(ProblemCode::Invalid);
                }
                let name = stem_of(save.path)?;
                let by = Saved::Program { numbered: save.is_numbered };
                let work = Work::Save { name, card, password: None, by };
                self.hand = Hand::Card(InHand::new(card));
                self.run(work);
            }
            Request::TagEdit(edit) => {
                let path = card_path(edit.path)?;
                // The number is the card's bytes. The memory of a 125 kHz card is its number, so there is no other part.
                if !edit.contents.is_empty() || edit.uid.is_empty() {
                    return Err(ProblemCode::Invalid);
                }
                let number = Raw::new(edit.uid).ok_or(ProblemCode::Invalid)?;
                let work = Work::Edit { path: path.clone(), revision: edit.revision, number, as_typed: edit.as_typed };
                self.hand = Hand::File(path);
                self.run(work);
            }
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(())
    }

    /// The screen that shows a write, a send or a read that a program asked for.
    pub(crate) fn run(&mut self, work: Work) {
        self.screen = Screen::Running { work, done: false };
    }

    /// What the last work gave, by the operation that was asked for.
    pub(crate) fn gives(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagRead) => self.read_result().map_or(JobFound::Unknown, JobFound::TagRead),
            Some(Operation::TagFacts) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagFacts),
            Some(Operation::TagSave) => self.saved_facts().map_or(JobFound::Unknown, JobFound::TagSave),
            Some(Operation::TagEdit) => self.facts_result().map_or(JobFound::Unknown, JobFound::TagEdit),
            Some(Operation::TagUse) => {
                let felt = if let Done::Used { felt } = self.done { felt } else { 0 };
                JobFound::TagUse(TagUseResult { asked: felt })
            }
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

    /// The facts of a saved card, only once it is truly saved, so a save that was refused gives nothing.
    fn saved_facts(&self) -> Option<TagFactsResult<'_>> {
        self.hand.card().filter(|hand| hand.path.is_some())?;
        self.facts_result()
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
            uid: card.data(),
            is_wrong: wrong(card).is_some(),
            check,
            right_check,
            memory: 0,
            revision: revision(card),
            // Its number is all that it says.
            name: "",
            facts: "",
            next: 0,
            missing_lists: "",
        })
    }

    /// Keeps the number of a card that was read, so an agent that asked `tag.read` gets its id.
    pub(crate) fn remember_id(&mut self, card: &Badge) {
        self.id = hex(card.data());
    }
}

/// The card of a kind and its bytes, or why it is not one.
pub(crate) fn card_of(kind: &str, number: &[u8]) -> Result<Badge, ProblemCode> {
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
pub(crate) fn card_path(path: &str) -> Result<Line, ProblemCode> {
    if !Rfid::CARD.opens(path) {
        return Err(ProblemCode::Unsupported);
    }
    Line::whole(path).ok_or(ProblemCode::TooLong)
}

/// Where a program saves a card, without the ending.
fn stem_of(path: &str) -> Result<Line, ProblemCode> {
    let stem = path.strip_suffix(".rfid").ok_or(ProblemCode::Unsupported)?;
    if !stem.starts_with("/ext/") {
        return Err(ProblemCode::Invalid);
    }
    Line::whole(path).ok_or(ProblemCode::TooLong)?;
    Ok(Line::of(stem))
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
