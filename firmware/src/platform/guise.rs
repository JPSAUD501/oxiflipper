// SPDX-License-Identifier: GPL-3.0-only

//! Who the device says it is, to a computer and to a phone: the name and the color of the case that the person chose, or
//! those that the factory wrote. The screens know what is chosen from the settings, and do not ask here.
//!
//! Whoever says it asks again each time, so nobody keeps an old name. A cable that is in and a phone that is there keep
//! the one that they know until they go.

use core::cell::Cell;

use embassy_sync::blocking_mutex::CriticalSectionMutex;
use oxiflipper_bluetooth::{Address, Name};
use oxiflipper_parts::identity::{Case, Identity};
use oxiflipper_second_core::Me;
use oxiflipper_ui::settings::{CaseColor, Settings};

use crate::bluetooth::chip;

/// What a device is called that does not know its name, as upstream does.
const NAMELESS: &str = "Flipper";

static CHOSEN: CriticalSectionMutex<Cell<Chosen>> =
    CriticalSectionMutex::new(Cell::new(Chosen { name: Name::EMPTY, case: None, is_whole: false }));

/// What is not chosen stays as it was made.
#[derive(Clone, Copy)]
struct Chosen {
    name: Name<8>,
    case: Option<Case>,
    /// The address and the name on the cable go with the name.
    is_whole: bool,
}

/// Makes it so, at the start and each time that the settings change or come from a card. The phones get what it gives,
/// from the owner of their roles.
#[must_use]
pub fn put_on(settings: &Settings, identity: &Identity) -> Me {
    let chosen = Chosen {
        name: settings.identity.name.get().map_or(Name::EMPTY, Name::new),
        case: match settings.advanced.case_color {
            CaseColor::Real => None,
            CaseColor::Black => Some(Case::Black),
            CaseColor::White => Some(Case::White),
            CaseColor::Clear => Some(Case::Transparent),
        },
        is_whole: settings.identity.address,
    };
    CHOSEN.lock(|cell| cell.set(chosen));
    let seen = seen(identity);
    Me { address: address(), name: Name::new(seen.name().unwrap_or(NAMELESS)), case: seen.case }
}

/// As programs and phones get to know the device.
pub fn seen(identity: &Identity) -> Identity {
    let Chosen { name, case, .. } = chosen();
    identity.known_as(Some(name.as_str()).filter(|name| !name.is_empty()), case)
}

/// As a computer lists it, where the name is also part of the serial number: a computer remembers a port by that.
pub fn on_the_cable(identity: &Identity) -> Identity {
    if chosen().is_whole { seen(identity) } else { *identity }
}

pub fn address() -> Address {
    let Chosen { name, is_whole, .. } = chosen();
    if is_whole && !name.is_empty() { Address::of_name(name.as_str()) } else { Address::of_chip(chip()) }
}

fn chosen() -> Chosen {
    CHOSEN.lock(|cell| cell.get())
}
