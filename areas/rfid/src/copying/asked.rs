// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: a copy.

use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, TagCopyPart, TagCopyResult, TagCopyResultEnd,
};
use oxiflipper_rfid::Card as Badge;
use oxiflipper_tags::Chip;
use oxiflipper_ui::Wrong;

use crate::{
    Done, InHand, Rfid, Work,
    asked::{card_of, card_path},
    screen::{Hand, Screen},
};

impl Rfid {
    pub(super) fn ask_copying(&mut self, request: &Request<'_>) -> Result<(), Wrong> {
        match request {
            Request::TagCopy(copy) => {
                // A 125 kHz card is its number, so there is no memory to copy on its own.
                if copy.part == TagCopyPart::Memory {
                    return Err(ProblemCode::Unsupported.into());
                }
                let (old, new) = (password_bytes(copy.password, "password")?, password_bytes(copy.lock, "lock")?);
                let (hand, card, from) = match copy.path {
                    "" => {
                        let card = card_of(copy.kind, copy.uid)?;
                        (Hand::Card(InHand::new(card)), card, None)
                    }
                    path => {
                        let path = card_path(path)?;
                        (Hand::File(path.clone()), card_of("EM4100", &[0; 5])?, Some(path))
                    }
                };
                // The guard only works when the number is in the card's own kind; a saved one is read later.
                let there = match (copy.over, &from) {
                    ([], _) | (_, Some(_)) => None,
                    (over, None) => Some(Badge::new(card.protocol(), over).ok_or(Wrong::value("over"))?),
                };
                let path = from.clone();
                let work = Work::Copy { card, there, old, new, path, from };
                self.hand = hand;
                self.run(work);
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        }
        Ok(())
    }

    pub(super) fn gives_copying(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagCopy) => JobFound::TagCopy(self.copy_result()),
            _ => JobFound::Unknown,
        }
    }

    fn copy_result(&self) -> TagCopyResult<'_> {
        let written = if let Done::Written(w) = &self.done { Some(w) } else { None };
        let end = written.map_or(TagCopyResultEnd::None, |w| w.end);
        let had = written.and_then(|w| w.had.as_ref()).map_or(&[][..], Badge::data);
        let total = match &self.screen {
            Screen::Running { work: Work::Copy { card, .. }, .. } => card.data().len() as u32,
            _ => had.len() as u32,
        };
        let is_full = matches!(end, TagCopyResultEnd::Copied | TagCopyResultEnd::Same);
        TagCopyResult {
            end,
            had,
            blank: written.and_then(|w| w.blank).map_or("", Chip::name),
            written: if is_full { total } else { 0 },
            total,
            is_locked: written.is_some_and(|w| w.password.is_some()),
            ..TagCopyResult::default()
        }
    }
}

/// Four bytes make a password, nothing makes none, and anything else is wrong. Zero is a password like any other.
fn password_bytes(bytes: &[u8], field: &'static str) -> Result<Option<u32>, Wrong> {
    match bytes {
        [] => Ok(None),
        [a, b, c, d] => Ok(Some(u32::from_be_bytes([*a, *b, *c, *d]))),
        _ => Err(Wrong::value(field)),
    }
}
