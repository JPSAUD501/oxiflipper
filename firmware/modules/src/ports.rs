// SPDX-License-Identifier: GPL-3.0-only

//! What the works of an area in several parts are done with. Whoever has the drivers gives all of it, whichever part it is.

use oxiflipper_area_badusb as badusb;
use oxiflipper_area_pins::{self as pins, Work};
use oxiflipper_ports::{
    Clock, DoorReader, Files, Keyboard, Modules, Pins, Power, Random, SerialBridge, SerialEar, Slot, Wires,
};

pub struct BadusbPorts<'p> {
    pub files: Files<'p>,
    pub keyboard: &'p mut dyn Keyboard,
    pub clock: &'p dyn Clock,
    pub random: &'p dyn Random,
}

impl<'p> BadusbPorts<'p> {
    pub(crate) fn script(self) -> badusb::Ports<'p> {
        badusb::Ports { files: self.files, keyboard: self.keyboard, clock: self.clock }
    }
}

pub struct PinsPorts<'p> {
    pub pins: &'p mut dyn Pins,
    pub power: &'p mut dyn Power,
    pub modules: &'p dyn Modules,
    pub slot: Slot<'p>,
    pub wires: &'p mut dyn Wires,
    pub bridge: &'p mut dyn SerialBridge,
    pub ear: &'p mut dyn SerialEar,
    pub reader: &'p mut dyn DoorReader,
    pub files: Files<'p>,
    pub clock: &'p dyn Clock,
}

impl<'p> PinsPorts<'p> {
    pub(crate) fn plain(self) -> pins::Parts<'p> {
        let Self { pins, power, modules, slot, clock, .. } = self;
        pins::Parts { pins, power, modules, slot, clock }
    }

    pub(crate) fn wired(self, change: &'p dyn Fn() -> Option<Work>) -> pins::WiredParts<'p> {
        let Self { power, wires, bridge, ear, reader, files, clock, .. } = self;
        pins::WiredParts { power, wires, bridge, ear, reader, files, clock, change }
    }
}
