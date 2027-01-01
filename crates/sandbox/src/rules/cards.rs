// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{KeyUse, Piece, ROW, RfidUse};
use oxiflipper_kit::{
    Nature, OnCoil, Part, Right, Rights, WireTalk,
    ibutton::Changes,
    rfid::{Gaps, Waves},
    signal::Carrier,
};

use crate::guard::{Needs, Rules, Takes};

/// What an app wants of the coil, and the gaps of it so far, which may lock something of a blank.
pub(crate) struct CoilUse<'a> {
    pub ask: RfidUse<'a>,
    pub gaps: Gaps,
}

impl<'a> CoilUse<'a> {
    pub fn new(ask: RfidUse<'a>, before: Gaps) -> Self {
        let mut gaps = before;
        if let RfidUse::Send { piece, .. } = ask {
            if piece.is_first {
                gaps = Gaps::NEW;
            }
            piece.bytes.as_chunks().0.iter().for_each(|bytes| gaps.feed(Waves::from_bytes(*bytes)));
        }
        Self { ask, gaps }
    }
}

impl Rules for CoilUse<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let (nature, needs) = match self.ask {
            RfidUse::WatchField | RfidUse::Listen(_) => (Nature::Listens, Needs::Start),
            // Nothing goes out before the last piece is here.
            RfidUse::Send { how: OnCoil::Ask(_), piece } if piece.is_last && self.gaps.are_final() => {
                (Nature::Sends, Needs::Final)
            }
            RfidUse::Send { .. } => (Nature::Sends, Needs::Start),
        };
        Some(Takes { part: Part::Rfid, right: Right::Card, nature, needs })
    }

    fn is_possible(&self) -> bool {
        match self.ask {
            RfidUse::WatchField => true,
            RfidUse::Listen(field) => is_field(field),
            RfidUse::Send { how, piece } => {
                are_waves(piece) && if let OnCoil::Ask(field) = how { is_field(field) } else { true }
            }
        }
    }

    fn goes_on(&self) -> bool {
        matches!(self.ask, RfidUse::Send { piece, .. } if !piece.is_last)
    }
}

/// Whether the device can make a field like this. One that is never off for a part of its waves would be no wave.
const fn is_field(Carrier { frequency, duty }: Carrier) -> bool {
    matches!(frequency, 10_000..=1_000_000) && matches!(duty, 1..=990_000)
}

const fn are_waves(piece: Piece<'_>) -> bool {
    piece.bytes.len().is_multiple_of(Waves::SIZE)
}

/// What an app wants of a key that is held there, and what it said to it since the last reset.
pub(crate) struct ContactUse<'a> {
    pub ask: KeyUse<'a>,
    before: Changes,
    pub after: Changes,
}

impl<'a> ContactUse<'a> {
    pub fn new(ask: KeyUse<'a>, mut before: Changes) -> Self {
        if let KeyUse::Talk { how: WireTalk { has_reset: true, .. }, .. } = ask {
            before = Changes::NEW;
        }
        let mut after = before;
        match ask {
            KeyUse::Talk { write, read, .. } => {
                write.iter().for_each(|byte| after.byte(*byte));
                (0..read).for_each(|_| after.byte(0xFF));
            }
            KeyUse::Bit { bit, .. } => after.bit(bit),
            _ => {}
        }
        Self { ask, before, after }
    }
}

impl Rules for ContactUse<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let nature = match self.ask {
            KeyUse::Listen | KeyUse::Memory { .. } => Nature::Listens,
            // A command is known once it is whole, and a blank may take it at its last bit.
            KeyUse::Talk { .. } | KeyUse::Bit { .. } if !self.before.are_there() && !self.after.are_there() => {
                Nature::Listens
            }
            _ => Nature::Sends,
        };
        Some(Takes { part: Part::ContactKey, right: Right::Card, nature, needs: Needs::Start })
    }

    fn is_possible(&self) -> bool {
        match self.ask {
            KeyUse::Talk { how, write, read } => {
                how.pause <= WireTalk::LONGEST_PAUSE && write.len().max(read.into()) <= ROW
            }
            KeyUse::Memory { read, .. } => usize::from(read) <= ROW,
            KeyUse::Say(piece) => are_waves(piece),
            KeyUse::Listen | KeyUse::Bit { .. } | KeyUse::Be { .. } => true,
        }
    }

    fn goes_on(&self) -> bool {
        matches!(self.ask, KeyUse::Say(piece) | KeyUse::Be { piece, .. } if !piece.is_last)
    }
}
