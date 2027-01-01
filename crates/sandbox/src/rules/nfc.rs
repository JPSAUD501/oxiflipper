// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::NfcRequest;
use oxiflipper_kit::{
    Came, Nature, Part, Right, Rights,
    nfc::{Frame, KnownTag, Weight},
};

use crate::guard::{Needs, Rules, Takes};

/// What an app wants, and what its frame does to a card.
pub(crate) struct NfcUse<'a> {
    pub ask: NfcRequest<'a>,
    weight: Weight,
}

impl<'a> NfcUse<'a> {
    pub fn new(ask: NfcRequest<'a>, tag: &KnownTag) -> Self {
        let weight = match ask {
            NfcRequest::Send { technology, frame: wave, .. } => {
                let mut frame = Frame::new();
                wave.put_in(&mut frame);
                tag.weigh(technology, &frame)
            }
            _ => Weight::Looks,
        };
        Self { ask, weight }
    }
}

impl Rules for NfcUse<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let (nature, needs) = match (self.ask, self.weight) {
            (NfcRequest::Look | NfcRequest::WatchField, _) => (Nature::Listens, Needs::Start),
            (NfcRequest::BeReader | NfcRequest::HoldField | NfcRequest::Be(_), _) => (Nature::Sends, Needs::Start),
            (NfcRequest::Send { .. } | NfcRequest::Reset(_), Weight::Looks) => (Nature::Listens, Needs::Any),
            (NfcRequest::Send { .. }, Weight::Final) => (Nature::Sends, Needs::Final),
            _ => (Nature::Sends, Needs::Begun),
        };
        Some(Takes { part: Part::Nfc, right: Right::Card, nature, needs })
    }

    fn is_possible(&self) -> bool {
        match self.ask {
            // What came whole over the wall is not cut.
            NfcRequest::Send { gap, within, .. } => gap.plus(within) <= Came::LONGEST_STEP,
            NfcRequest::Reset(time) => time <= Came::LONGEST_STEP,
            _ => true,
        }
    }
}
