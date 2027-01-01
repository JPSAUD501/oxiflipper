// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::OnAir;
use oxiflipper_kit::{Nature, Part, Right, Rights, Sent, Tuning, signal::Carrier, subghz::is_frequency};

use crate::guard::{Needs, Rules, Takes};

impl Rules for OnAir<'_> {
    fn takes(&self, named: Rights) -> Option<Takes> {
        let (part, nature) = match self {
            Self::SendInfrared { .. } | Self::SendRaw { .. } | Self::MakeInfrared { .. } => {
                (Part::Infrared, Nature::Sends)
            }
            Self::ListenInfrared | Self::ListenInfraredRaw { .. } => (Part::Infrared, Nature::Listens),
            Self::SendCode { .. }
            | Self::SendPulses { .. }
            | Self::SendPacket { .. }
            | Self::MakeRadio { .. }
            | Self::SendFile { .. }
            | Self::PressFile { .. } => (Part::SubGhz, Nature::Sends),
            Self::Buttons { .. }
            | Self::Listen { .. }
            | Self::ListenRaw { .. }
            | Self::ListenForPackets { .. }
            | Self::Strength { .. } => (Part::SubGhz, Nature::Listens),
            Self::Mirror(Some(_)) => (Part::Pins, Nature::Serves),
            Self::MaySend { .. }
            | Self::Region
            | Self::Frequency { .. }
            | Self::Preset { .. }
            | Self::Has(_)
            | Self::Mirror(None) => return None,
        };
        // What comes out of a pin is what the radio hears or sends, so it takes the rights of both.
        let right = if part == Part::Pins && named.has(Right::Radio) { Right::Pins } else { Right::Radio };
        Some(Takes { part, right, nature, needs: Needs::Start })
    }

    fn is_possible(&self) -> bool {
        let is_there =
            |on: &Tuning, is_for_packets| is_frequency(on.frequency) && on.preset.is_for_packets() == is_for_packets;
        match self {
            Self::SendRaw { carrier, .. } | Self::MakeInfrared { carrier, .. } => {
                let Carrier { frequency, duty } = carrier;
                (10_000..=1_000_000).contains(frequency) && (1..=1_000_000).contains(duty)
            }
            Self::SendCode { on, .. }
            | Self::SendPulses { on, .. }
            | Self::MakeRadio { on, .. }
            | Self::Listen { on }
            | Self::ListenRaw { on, .. } => is_there(on, false),
            Self::SendPacket { bytes, on, .. } => is_there(on, true) && bytes.len() <= Sent::LONGEST_PACKET,
            Self::ListenForPackets { on } => is_there(on, true),
            Self::Strength { on } => is_frequency(on.frequency),
            Self::MaySend { frequency } => is_frequency(*frequency),
            Self::SendInfrared { .. }
            | Self::ListenInfrared
            | Self::ListenInfraredRaw { .. }
            | Self::SendFile { .. }
            | Self::PressFile { .. }
            | Self::Buttons { .. }
            | Self::Region
            | Self::Frequency { .. }
            | Self::Preset { .. }
            | Self::Has(_)
            | Self::Mirror(_) => true,
        }
    }

    fn goes_on(&self) -> bool {
        matches!(self, Self::SendRaw { goes_on: true, .. } | Self::SendPulses { goes_on: true, .. })
    }
}
