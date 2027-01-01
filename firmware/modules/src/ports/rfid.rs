// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "rfid"))]

use oxiflipper_area_rfid::Ports;
pub use oxiflipper_area_rfid::{self as rfid, Rfid};
use oxiflipper_ports::{Clock, Coil, Files, Random};
use oxiflipper_ui::Permit;

pub struct RfidPorts<'p> {
    pub files: Files<'p>,
    pub coil: &'p mut dyn Coil,
    pub clock: &'p dyn Clock,
    pub random: &'p dyn Random,
}

impl<'p> RfidPorts<'p> {
    pub(crate) fn with(self, permit: Option<&'p Permit>) -> Ports<'p> {
        let Self { files, coil, clock, random } = self;
        Ports { files, coil, clock, random, permit }
    }
}
