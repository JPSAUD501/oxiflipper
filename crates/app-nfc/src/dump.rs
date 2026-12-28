// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{
    CardId, Family, NfcCard,
    nfc::{
        a, b,
        blocks::{CardA, CardB},
    },
};
use oxiflipper_slix::Slix;
use oxiflipper_type4::Rest;

use crate::read::Who;

/// How much of a DESFire or of a FeliCa there is room for. What a larger one has besides is missing, and the app hears so.
pub(crate) const ROOM: usize = 2880;
/// The longest message of a Type 4 Tag that there is room for.
pub(crate) const MESSAGE: usize = 2560;
/// Of a tag of ISO 15693, with a byte about each of its blocks.
pub(crate) const BLOCKS: usize = 2560;

/// The card that was read last, or that the device is. It is for one app: the next one gets it empty.
#[derive(Default)]
pub struct Held {
    pub(crate) dump: Dump,
    /// What the app heard of it, when it was read from a card.
    pub(crate) card: Option<NfcCard>,
    /// It was there the last time that anybody looked.
    pub(crate) there: Option<Who>,
    /// Where the changes go of the file that the device is the card of, and the [`sum`](crate::file::sum) of what is kept.
    pub(crate) file: Option<(Line, u64)>,
}

impl Held {
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Default)]
pub(crate) enum Dump {
    #[default]
    Nothing,
    A(a::Identity),
    /// One that takes messages, of which nothing more is known.
    Blocks(CardA),
    B(b::Identity),
    BlocksB(CardB),
    Ultralight(oxiflipper_ultralight::Card),
    Type4 {
        rest: Rest,
        memory: [u8; MESSAGE],
    },
    Desfire {
        card: CardA,
        used: usize,
        memory: [u8; ROOM],
    },
    Bank {
        card: CardA,
        data: oxiflipper_emv::Card,
    },
    St25tb(oxiflipper_st25tb::Memory),
    Felica(oxiflipper_felica::Card<[u8; ROOM]>),
    V {
        card: oxiflipper_iso15693::Card<[u8; BLOCKS]>,
        slix: Option<Slix>,
    },
}

impl Dump {
    /// Begins another card in the place of this one. It is never a part of who calls it, because a card goes over the stack
    /// on its way here.
    #[inline(never)]
    pub fn renew(&mut self, make: impl FnOnce() -> Self) -> &mut Self {
        *self = make();
        self
    }

    fn uid(&self) -> &[u8] {
        match self {
            Self::Nothing => &[],
            Self::A(card) => card.uid.bytes(),
            Self::Blocks(card) | Self::Desfire { card, .. } | Self::Bank { card, .. } => card.identity.uid.bytes(),
            Self::B(card) | Self::BlocksB(CardB(card)) => &card.uid,
            Self::Ultralight(card) => card.identity.uid.bytes(),
            Self::Type4 { rest, .. } => rest.identity.uid.bytes(),
            Self::St25tb(card) => &card.identity.uid,
            Self::Felica(card) => &card.identity.idm,
            Self::V { card, .. } => &card.uid,
        }
    }

    fn identity(&self) -> Option<a::Identity> {
        match self {
            Self::A(identity) => Some(*identity),
            Self::Blocks(card) | Self::Desfire { card, .. } | Self::Bank { card, .. } => Some(card.identity),
            Self::Ultralight(card) => Some(card.identity),
            Self::Type4 { rest, .. } => Some(rest.identity),
            _ => None,
        }
    }

    pub fn card(&self, family: Family) -> Option<NfcCard> {
        let kind = self.identity().map(|card| (card.atqa, card.sak));
        Some(NfcCard { family, id: CardId::new(self.uid())?, kind })
    }

    /// Makes a card that is only this number. None is that the device cannot be it.
    pub fn make_number(&mut self, card: &NfcCard) -> Option<()> {
        match card.family {
            Family::Felica => {
                // Nobody knows what it can do, so it says what a phone says that is such a card.
                let identity = oxiflipper_felica::Identity { idm: card.id.as_slice().try_into().ok()?, pmm: [0xFF; 8] };
                let Self::Felica(felica) = self.renew(|| Self::Felica(oxiflipper_felica::Card::new())) else {
                    return None;
                };
                felica.clear(identity, identity.kind());
            }
            Family::Iso15693 | Family::Slix => {
                let uid = card.id.as_slice().try_into().ok()?;
                let make = || Self::V { card: oxiflipper_iso15693::Card::new(), slix: None };
                let Self::V { card, .. } = self.renew(make) else { return None };
                card.uid = uid;
            }
            _ => *self = Self::A(identity(card)?),
        }
        Some(())
    }
}

/// Who a card of type A says it is. None is that it is of another type, or that no card has such a number.
pub(crate) fn identity(card: &NfcCard) -> Option<a::Identity> {
    let has_blocks = match card.family {
        Family::TypeA | Family::Ultralight => false,
        Family::Desfire | Family::Ntag4xx | Family::Type4 | Family::Emv => true,
        _ => return None,
    };
    let uid = a::Uid::new(card.id.as_slice())?;
    // As most cards with a number of this length say it.
    let first = if uid.bytes().len() == 4 { 0x04 } else { 0x44 };
    let (atqa, sak) = card.kind.unwrap_or(([0, first], if has_blocks { 0x20 } else { 0 }));
    Some(a::Identity { uid, atqa, sak })
}
