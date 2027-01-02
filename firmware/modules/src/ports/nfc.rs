// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "nfc"))]

pub use oxiflipper_area_nfc::{self as nfc, Nfc};
use oxiflipper_ports::{Clock, Files, Near, Random, Ticks};

pub use crate::antenna::{Acts, LentAntenna, Talks};

pub struct NfcPorts<'p> {
    pub files: Files<'p>,
    /// None of it for a work that is not [with a card](nfc::Role).
    pub antenna: LentAntenna<'p>,
    pub clock: &'p dyn Clock,
    /// The time of that clock, for the card that the device is.
    pub ticks: &'p dyn Ticks,
    pub random: &'p dyn Random,
}

impl<'p> NfcPorts<'p> {
    pub(crate) fn near(self) -> nfc::Ports<'p, impl Near> {
        let Self { files, antenna, clock, ticks, random } = self;
        nfc::Ports { files, near: antenna, clock, ticks, random }
    }
}
