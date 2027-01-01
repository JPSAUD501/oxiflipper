// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks for, and what it gets. A write, a send or a read with no screen of the person's own runs
//! on [`Screen::Running`], which shows that the device is acting; `ask` opens the area in the state that shows the one
//! operation, so `work` begins it at once, and `gives` reads the result off that state once the work is over. Which
//! operations there are is with the part that does them.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::{Operation, ProblemCode, Request, TagFactsResult, TagReadTechnology};
use oxiflipper_rfid::{Card as Badge, Protocol};
use oxiflipper_ui::{Area as _, Wrong};

use crate::{
    Rfid, Work,
    card::wrong,
    job::revision,
    screen::{Place, Screen},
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
        is_about_it && is_read && self.hand.card().is_some_and(|hand| hand.path.is_none())
    }

    /// Goes on with that card.
    pub(crate) fn go_on_with(&mut self, work: Work) -> Result<(), Wrong> {
        if matches!(
            self.screen,
            Screen::Naming { .. }
                | Screen::Password { .. }
                | Screen::Dial { .. }
                | Screen::Bytes { .. }
                | Screen::Numbers { .. }
        ) {
            return Err(ProblemCode::Busy.into());
        }
        self.way.cut(Place::is_of_thing);
        self.way.push(Place::Found(0));
        self.run(work);
        Ok(())
    }

    /// The screen that shows a write, a send or a read that a program asked for.
    pub(crate) fn run(&mut self, work: Work) {
        self.screen = Screen::Running { work, done: false };
    }

    /// Keeps the number of a card that was read, so an agent that asked `tag.read` gets its id.
    pub(crate) fn remember_id(&mut self, card: &Badge) {
        self.id = hex(card.data());
    }

    /// What one card is.
    pub(crate) fn facts_result(&self) -> Option<TagFactsResult<'_>> {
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
            revision: revision(card),
            ..TagFactsResult::default()
        })
    }
}

/// The card of a kind and its bytes, or why it is not one.
pub(crate) fn card_of(kind: &str, number: &[u8]) -> Result<Badge, Wrong> {
    let protocol = Protocol::named(kind).ok_or(ProblemCode::Unsupported)?;
    Badge::new(protocol, number).ok_or(Wrong::value("uid"))
}

/// A path that this area opens. A file of another area is UNSUPPORTED, so the shell asks the next area; only a path that
/// is of this area and wrong is INVALID.
pub(crate) fn card_path(path: &str) -> Result<Line, Wrong> {
    if !Rfid::CARD.opens(path) {
        return Err(ProblemCode::Unsupported.into());
    }
    Line::whole(path).ok_or(Wrong::too_long("path"))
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
