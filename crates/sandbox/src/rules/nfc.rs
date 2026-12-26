// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::NfcRequest;
use oxiflipper_kit::{Came, LONGEST_COMMAND, Nature, Part, Right, Rights, Role};

use crate::guard::{Needs, Rules, Takes};

impl Rules for NfcRequest<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let (nature, needs) = match self {
            Self::Read(_) | Self::Save(_) | Self::WatchField => (Nature::Listens, Needs::Start),
            Self::Talk(_) | Self::Be(_) | Self::Write(_) | Self::HoldField | Self::BeReader => {
                (Nature::Sends, Needs::Start)
            }
            Self::Exchange { .. } | Self::Answer(_) | Self::Send { .. } | Self::Reset(_) | Self::Prepare { .. } => {
                (Nature::Sends, Needs::Begun)
            }
        };
        Some(Takes { part: Part::Nfc, right: Right::Card, nature, needs })
    }

    fn is_possible(&self) -> bool {
        match self {
            Self::Exchange { say, .. } => say.len() <= LONGEST_COMMAND,
            // What came whole over the wall is not cut.
            Self::Send { gap, within, .. } => gap.plus(*within) <= Came::LONGEST_STEP,
            Self::Reset(time) => *time <= Came::LONGEST_STEP,
            Self::Be(Role::Ntag { memory, .. }) => memory.len() <= Role::LONGEST_MEMORY,
            _ => true,
        }
    }
}
