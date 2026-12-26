// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ports::{Battery, Charge};
use oxiflipper_services::battery::Use;

use crate::power;

pub struct Kept;

impl Battery for Kept {
    fn charge(&self) -> Charge {
        let battery = power::known().battery;
        Charge {
            percent: battery.map(|(reading, _)| reading.level),
            is_charging: battery.is_some_and(|(_, does)| does == Use::Charging),
        }
    }
}
