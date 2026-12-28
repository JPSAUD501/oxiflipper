// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_area_badusb::Ports;
use oxiflipper_ports::{Clock, Files, Keyboard, Random};

pub struct BadusbPorts<'p> {
    pub files: Files<'p>,
    pub keyboard: &'p mut dyn Keyboard,
    pub clock: &'p dyn Clock,
    pub random: &'p dyn Random,
}

impl<'p> BadusbPorts<'p> {
    pub(crate) fn script(self) -> Ports<'p> {
        Ports { files: self.files, keyboard: self.keyboard, clock: self.clock }
    }
}
