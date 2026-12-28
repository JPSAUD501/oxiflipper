// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: a copy and an unlock.

use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, RfidUnlockResult, TagCopyPart, TagCopyResult, TagCopyResultEnd,
};
use oxiflipper_rfid::{Card as Badge, Protocol};
use oxiflipper_tags::Chip;
use oxiflipper_ui::Wrong;

use crate::{
    Done, First, InHand, Rfid, Work, Written,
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
            Request::RfidUnlock(unlock) => {
                if unlock.passwords.len() % 4 != 0 {
                    return Err(Wrong::value("passwords"));
                }
                let first =
                    First::of(unlock.passwords.as_chunks::<4>().0.iter().map(|bytes| u32::from_be_bytes(*bytes)));
                // An unlocked T5577 reads as an EM4100, so the number it will say is read as one.
                let there = match unlock.over {
                    [] => None,
                    over => Some(Badge::new(Protocol::Em4100, over).ok_or(Wrong::value("over"))?),
                };
                let work = Work::Unlock { there, first, and_known: unlock.and_known };
                self.run(work);
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        }
        Ok(())
    }

    pub(super) fn gives_copying(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::TagCopy) => JobFound::TagCopy(self.copy_result()),
            Some(Operation::RfidUnlock) => JobFound::RfidUnlock(self.unlock_result()),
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

    fn unlock_result(&self) -> RfidUnlockResult<'_> {
        let written = if let Done::Written(w) = self.done { w } else { Written::default() };
        RfidUnlockResult {
            end: written.end,
            password: self.opened.as_ref().map_or(&[][..], <[u8; 4]>::as_slice),
            kept_number: written.kept_number,
            skipped: written.skipped,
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
