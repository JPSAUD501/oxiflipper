// SPDX-License-Identifier: GPL-3.0-only

//! What the works of an area in several parts are done with. Whoever has the drivers gives all of it, whichever part it is.

use oxiflipper_app::Tell;
use oxiflipper_area_badusb as badusb;
use oxiflipper_area_diagnostics::job as diagnostics;
use oxiflipper_area_files as files;
use oxiflipper_area_pins::{self as pins, Work};
use oxiflipper_ports::{
    Card, Clock, DoorReader, Ear, Emitter, Files, Images, Keyboard, Modules, Pins, Power, Random, SerialBridge,
    SerialEar, Slot, Stop, Wires,
    bench::{Air, Body, Cable, Coil, Inside, Reader},
};
use oxiflipper_update::Workspace;

pub struct FilesPorts<'p> {
    pub card: &'p dyn Card,
    pub images: &'p dyn Images,
    pub clock: &'p dyn Clock,
    /// Only the part that unpacks an archive uses it.
    pub space: &'p mut Workspace,
}

impl FilesPorts<'_> {
    pub(crate) fn worker<'w>(&'w self, stop: &'w Stop, tell: &'w Tell<'w, files::Found>) -> files::Worker<'w> {
        files::Worker { card: self.card, images: self.images, clock: self.clock, stop, tell }
    }
}

pub struct DiagnosticsPorts<'p> {
    pub clock: &'p dyn Clock,
    pub inside: &'p dyn Inside,
    pub body: &'p mut dyn Body,
    pub card: &'p dyn Card,
    pub air: &'p mut dyn Air,
    pub coil: &'p mut dyn Coil,
    pub cable: &'p mut dyn Cable,
    pub reader: &'p mut dyn Reader,
    pub ear: &'p mut dyn Ear,
    pub pin: &'p mut dyn Emitter,
}

impl<'p> DiagnosticsPorts<'p> {
    pub fn own(self) -> diagnostics::Ports<'p> {
        let Self { clock, inside, body, card, .. } = self;
        diagnostics::Ports { clock, inside, body, card }
    }

    pub fn reach(self) -> diagnostics::ReachPorts<'p> {
        let Self { clock, inside, air, coil, cable, reader, ear, pin, .. } = self;
        diagnostics::ReachPorts { clock, inside, air, coil, cable, reader, ear, pin }
    }
}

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
