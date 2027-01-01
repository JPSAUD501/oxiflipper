// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Family,
    nfc::{
        a, b,
        blocks::{CardA, CardB},
    },
};
use oxiflipper_slix::Slix;
use oxiflipper_type4::Rest;

use crate::{CardId, NfcCard};

/// How much of a DESFire or of a FeliCa there is room for. What a larger one has besides is missing, and the app hears so.
pub const ROOM: usize = 2880;
/// The longest message of a Type 4 Tag that there is room for.
pub const MESSAGE: usize = 2560;
/// Of a tag of ISO 15693, with a byte about each of its blocks.
pub const BLOCKS: usize = 2560;

/// A whole card, as it was read or as a file has it. It takes about 3 KB, and there is one place for it in an app.
#[derive(Default)]
pub enum Dump {
    #[default]
    Nothing,
    /// One of type A, of which nothing more is known.
    A(a::Identity),
    /// One that takes messages, of which nothing more is known.
    Blocks(CardA),
    /// The same two of type B.
    B(b::Identity),
    BlocksB(CardB),
    Ultralight(oxiflipper_ultralight::Card),
    Type4 {
        rest: Rest,
        memory: [u8; MESSAGE],
    },
    Desfire {
        card: CardA,
        /// How much of the memory has something in it.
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
    pub(crate) fn renew(&mut self, make: impl FnOnce() -> Self) -> &mut Self {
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

    pub(crate) fn identity(&self) -> Option<a::Identity> {
        match self {
            Self::A(identity) => Some(*identity),
            Self::Blocks(card) | Self::Desfire { card, .. } | Self::Bank { card, .. } => Some(card.identity),
            Self::Ultralight(card) => Some(card.identity),
            Self::Type4 { rest, .. } => Some(rest.identity),
            _ => None,
        }
    }

    /// What it says of itself. None is that there is no card.
    pub fn card(&self, family: Family) -> Option<NfcCard> {
        let kind = self.identity().map(|card| (card.atqa, card.sak));
        Some(NfcCard { family, id: CardId::new(self.uid())?, kind })
    }
}
