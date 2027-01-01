// SPDX-License-Identifier: GPL-3.0-only

//! What a paired program asks of this part, and what it gets: an unlock.

use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request, RfidUnlockResult};
use oxiflipper_rfid::{Card as Badge, Protocol};
use oxiflipper_ui::Wrong;

use crate::{First, Rfid, Work};

impl Rfid {
    pub(super) fn ask_unlocking(&mut self, request: &Request<'_>) -> Result<(), Wrong> {
        let Request::RfidUnlock(unlock) = request else { return Err(ProblemCode::Unsupported.into()) };
        if unlock.passwords.len() % 4 != 0 {
            return Err(Wrong::value("passwords"));
        }
        let first = First::of(unlock.passwords.as_chunks::<4>().0.iter().map(|bytes| u32::from_be_bytes(*bytes)));
        // An unlocked T5577 reads as an EM4100, so the number it will say is read as one.
        let there = match unlock.over {
            [] => None,
            over => Some(Badge::new(Protocol::Em4100, over).ok_or(Wrong::value("over"))?),
        };
        let work = Work::Unlock { there, first, and_known: unlock.and_known };
        self.run(work);
        Ok(())
    }

    pub(super) fn gives_unlocking(&self) -> JobFound<'_> {
        match self.asked {
            Some(Operation::RfidUnlock) => JobFound::RfidUnlock(self.unlock_result()),
            _ => JobFound::Unknown,
        }
    }

    fn unlock_result(&self) -> RfidUnlockResult<'_> {
        let written = self.written();
        RfidUnlockResult {
            end: written.end,
            password: self.opened.as_ref().map_or(&[][..], <[u8; 4]>::as_slice),
            kept_number: written.kept_number,
            skipped: written.skipped,
        }
    }
}
