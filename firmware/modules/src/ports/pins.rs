// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "pins"))]

pub use oxiflipper_area_pins::{self as pins, Pins};
use oxiflipper_area_pins::{Parts, UartParts, WiredParts, Work};
pub use oxiflipper_ports::Permit;
use oxiflipper_ports::{Clock, DoorReader, Files, Modules, Power, SerialBridge, SerialEar, Slot, Wires};

pub struct PinsPorts<'p> {
    pub pins: &'p mut dyn oxiflipper_ports::Pins,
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

    pub(crate) fn wired(self) -> WiredParts<'p> {
        let Self { power, wires, reader, files, clock, .. } = self;
        WiredParts { power, wires, reader, files, clock }
    }

    pub(crate) fn uart(self, change: &'p dyn Fn() -> Option<Work>) -> UartParts<'p> {
        let Self { bridge, ear, clock, .. } = self;
        UartParts { bridge, ear, clock, change }
    }
}
