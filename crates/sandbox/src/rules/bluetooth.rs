// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::OnBluetooth;
use oxiflipper_kit::{BluetoothRole, Nature, Part, Right, Rights};

use crate::guard::{Needs, Rules, Takes};

impl Rules for OnBluetooth<'_> {
    fn takes(&self, named: Rights) -> Option<Takes> {
        let part = Part::Bluetooth;
        // Either of them may be what it is there for.
        let any = if named.has(Right::Keyboard) { Right::Keyboard } else { Right::Accessory };
        Some(match self {
            Self::Be(role) => role
                .read(|role| {
                    let nature =
                        if matches!(role, BluetoothRole::Controls(_)) { Nature::Sends } else { Nature::Serves };
                    Takes { part, right: role.right(), nature, needs: Needs::Start }
                })
                .ok()?,
            Self::Press(_) => Takes { part, right: Right::Keyboard, nature: Nature::Sends, needs: Needs::Begun },
            Self::Send { .. } => Takes { part, right: any, nature: Nature::Serves, needs: Needs::Begun },
            Self::Forget => Takes { part, right: any, nature: Nature::Listens, needs: Needs::Start },
            Self::Beacon(beacon) => Takes {
                part: Part::Beacon,
                right: Right::Accessory,
                nature: Nature::Sends,
                needs: Needs::Signal(beacon.address, beacon.kind),
            },
        })
    }

    fn is_possible(&self) -> bool {
        match self {
            Self::Be(role) => role.read(|role| role.is_possible()).unwrap_or(false),
            Self::Beacon(beacon) => beacon.pace.is_possible(),
            Self::Press(_) | Self::Send { .. } | Self::Forget => true,
        }
    }
}
