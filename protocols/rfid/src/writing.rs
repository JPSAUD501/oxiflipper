// SPDX-License-Identifier: GPL-3.0-only

use crate::Card;

/// Whether a blank took what was written to it. Nothing but reading it again tells, because no blank answers.
///
/// Nobody knows either which chip a blank has. So each try writes it as a [T5577](crate::t5577) and as an
/// [EM4305](crate::em4305), and then reads.
///
/// It says nothing about the password of the card, which does not come with what is read. And a card that had the same
/// data before is as it should be from the start, whether it took anything or not.
#[derive(Clone, Copy, Debug)]
pub struct Writing {
    wanted: Card,
    others: u8,
}

/// How far a write is. All but the first one go on with another try, for as long as the person wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    Written,
    Again,
    /// There is a card that can be read, and it does not become what it should.
    Refused,
    /// It takes longer than it should, so maybe the card is in the wrong place.
    Slow,
}

impl Writing {
    /// How long the field is off before each try, in milliseconds.
    pub const HALT: u32 = 5;
    /// How long the field is on before the first gap, in milliseconds. A T5577 feels no gap in the first 3 ms (table 8-1 of
    /// its data sheet).
    pub const WAKE: u32 = 5;
    /// How long to listen for the card after a try, in milliseconds. The field is on for all of it.
    pub const READ_BACK: u32 = 2000;
    /// How long the field is off after that, in milliseconds.
    pub const PAUSE: u32 = 50;
    /// How long a write takes before it is slow, in milliseconds.
    pub const PATIENCE: u32 = 10_000;
    /// How often another card is read before it is clear that this one does not change.
    const REFUSALS: u8 = 5;

    /// What has to come back is the card [as it is written](Card::as_written), not as it was typed. None where that is
    /// none, so that nobody could tell whether it is there.
    pub fn new(card: &Card) -> Option<Self> {
        card.as_written().map(|wanted| Self { wanted, others: 0 })
    }

    /// What a try did, by the card that was read after it, if any, and the time since the first one started.
    pub fn judge(&mut self, heard: Option<Card>, elapsed: u32) -> Progress {
        match heard {
            Some(card) if card == self.wanted => return Progress::Written,
            Some(_) => self.others = self.others.saturating_add(1),
            None => {}
        }
        if self.others >= Self::REFUSALS {
            Progress::Refused
        } else if elapsed > Self::PATIENCE {
            Progress::Slow
        } else {
            Progress::Again
        }
    }
}
