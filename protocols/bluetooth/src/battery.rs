// SPDX-License-Identifier: GPL-3.0-only

//! The battery, in Bluetooth's own service.

use crate::{Characteristic, Properties, Security, Service, Size, Uuid};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// From 0 to 100.
    Level,
    /// See [`state`].
    State,
}

pub const SERVICE: Service<Part> = {
    const fn part(number: u16) -> Characteristic {
        Characteristic {
            uuid: Uuid::Short(number),
            properties: Properties::READ.and(Properties::NOTIFY),
            security: Security::Authenticated,
            size: Size::Always(1),
            report: None,
        }
    }
    Service { uuid: Uuid::Short(0x180F), parts: &[(Part::Level, part(0x2A19)), (Part::State, part(0x2A1A))], spare: 1 }
};

/// The value of [`Part::State`]: four answers of two bits, in which 2 is no and 3 is yes. There is a battery, whether it
/// gives power, whether it is being charged, and whether it is almost empty.
pub const fn state(is_charging: bool, is_almost_empty: bool) -> u8 {
    const fn answer(is_so: bool) -> u8 {
        if is_so { 3 } else { 2 }
    }
    answer(true) | answer(!is_charging) << 2 | answer(is_charging) << 4 | answer(is_almost_empty) << 6
}
