// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_area_pins::{Parts, WiredParts, Work};
use oxiflipper_ports::{Clock, DoorReader, Files, Modules, Pins, Power, SerialBridge, SerialEar, Slot, Wires};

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
    pub(crate) fn plain(self) -> Parts<'p> {
        let Self { pins, power, modules, slot, clock, .. } = self;
        Parts { pins, power, modules, slot, clock }
    }

    pub(crate) fn wired(self, change: &'p dyn Fn() -> Option<Work>) -> WiredParts<'p> {
        let Self { power, wires, bridge, ear, reader, files, clock, .. } = self;
        WiredParts { power, wires, bridge, ear, reader, files, clock, change }
    }
}
