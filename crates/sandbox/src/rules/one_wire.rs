// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{ROW, WireUse};
use oxiflipper_kit::{
    Nature, Part, Right, Rights, WireTalk,
    ibutton::{Chip, Rom},
};

use crate::guard::{Needs, Rules, Takes};

impl Rules for WireUse<'_> {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let (nature, needs) = match self {
            Self::Open(_) | Self::Talk { .. } | Self::Bit { .. } | Self::Next { .. } => (Nature::Listens, Needs::Start),
            Self::Be { .. } => (Nature::Serves, Needs::Start),
            Self::Answer { .. } => (Nature::Serves, Needs::Begun),
        };
        Some(Takes { part: Part::OneWire, right: Right::Pins, nature, needs })
    }

    fn is_possible(&self) -> bool {
        match self {
            Self::Talk { how, write, read } => {
                how.pause <= WireTalk::LONGEST_PAUSE && write.len().max((*read).into()) <= ROW
            }
            Self::Be { number, knows_overdrive, commands, .. } => {
                Chip::new(Rom(*number), *knows_overdrive, commands.as_slice()).is_some()
            }
            Self::Answer { says, .. } => says.len() <= Chip::SAYS,
            Self::Open(_) | Self::Bit { .. } | Self::Next { .. } => true,
        }
    }
}
