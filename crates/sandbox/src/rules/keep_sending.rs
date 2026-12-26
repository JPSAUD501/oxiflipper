// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Nature, Part, Right, Rights};

use crate::{
    guard::{Needs, Rules, Takes},
    hardware::KeepSending,
};

impl Rules for KeepSending {
    fn takes(&self, _: Rights) -> Option<Takes> {
        let right = match self.0 {
            Part::Infrared | Part::SubGhz => Right::Radio,
            _ => Right::Card,
        };
        Some(Takes { part: self.0, right, nature: Nature::Sends, needs: Needs::Start })
    }

    fn is_possible(&self) -> bool {
        matches!(self.0, Part::Infrared | Part::SubGhz | Part::Nfc | Part::Rfid | Part::ContactKey)
    }
}
