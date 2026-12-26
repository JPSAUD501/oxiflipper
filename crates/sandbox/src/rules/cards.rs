// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{KeyUse, RfidUse};
use oxiflipper_kit::{
    Nature, Part, Right, Rights,
    rfid::t5577::{self, Block},
    signal::Carrier,
};

use crate::guard::{Needs, Rules, Takes};

impl Rules for RfidUse<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let (nature, needs) = match self {
            Self::Read | Self::ReadOnly(_) | Self::Listen(_) | Self::WatchField | Self::Record { .. } => {
                (Nature::Listens, Needs::Start)
            }
            Self::Be(_)
            | Self::BePulses { .. }
            | Self::Play { .. }
            | Self::HoldField(_)
            | Self::SendPulses { .. }
            | Self::Ask { .. }
            | Self::Write(_)
            | Self::WriteT5577 { .. }
            | Self::WriteBlocks { .. }
            | Self::WriteEm4305(_) => (Nature::Sends, Needs::Start),
            Self::LockBlock { .. } => (Nature::Sends, Needs::Final),
        };
        Some(Takes { part: Part::Rfid, right: Right::Card, nature, needs })
    }

    fn is_possible(&self) -> bool {
        match self {
            Self::HoldField(frequency) => (100_000..=150_000).contains(frequency),
            Self::Listen(field) | Self::Record { field, .. } | Self::Ask { field, .. } => {
                let Carrier { frequency, duty } = *field;
                (10_000..=1_000_000).contains(&frequency) && (1..=1_000_000).contains(&duty)
            }
            Self::WriteBlocks { blocks, password } => {
                let mut room = [Block { page: t5577::Page::First, at: 0, data: 0 }; MOST_BLOCKS + 1];
                t5577::write_blocks(blocks.copy_to(&mut room), *password).is_some()
            }
            Self::LockBlock { block: Block { page, at, data }, password } => {
                t5577::write_block(*page, *at, *data, true, *password).is_some()
            }
            _ => true,
        }
    }
}

/// [`t5577::write_blocks`] takes no more.
const MOST_BLOCKS: usize = 9;

impl Rules for KeyUse<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let nature = match self {
            Self::Read | Self::Save(_) => Nature::Listens,
            Self::Be(_) | Self::Write(_) => Nature::Sends,
        };
        Some(Takes { part: Part::ContactKey, right: Right::Card, nature, needs: Needs::Start })
    }

    fn is_possible(&self) -> bool {
        true
    }
}
