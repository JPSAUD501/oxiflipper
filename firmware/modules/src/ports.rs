// SPDX-License-Identifier: GPL-3.0-only

//! What the works of an area in several parts are done with. Whoever has the drivers gives all of it, whichever part it is.

use oxiflipper_app::Tell;
use oxiflipper_archive::WINDOW;
use oxiflipper_area_badusb as badusb;
use oxiflipper_area_diagnostics::job as diagnostics;
use oxiflipper_area_files as files;
use oxiflipper_area_nfc as nfc;
use oxiflipper_area_pins::{self as pins, Work};
use oxiflipper_nfc as radio;
use oxiflipper_ports::{
    Card, Clock, DoorReader, Ear, Emitter, Files, Guise, Images, Keyboard, Modules, Near, NearFault, Permit, Pins,
    Power, Random, SerialBridge, SerialEar, Slot, Stop, Ticks, Wires,
    bench::{Air, Body, Cable, Coil, Inside, Reader},
};

use crate::Begun;

pub struct FilesPorts<'p> {
    pub card: &'p dyn Card,
    /// None for a work of which [`may_open_image`](files::Work::may_open_image) says no.
    pub images: Option<&'p dyn Images>,
    pub clock: &'p dyn Clock,
    /// Only the part that unpacks an archive uses it.
    pub window: &'p mut [u8; WINDOW],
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

/// The antenna for cards. [`Near`] is one long wait with the driver in it, so here the firmware begins that wait in memory
/// of its own, and a part only asks whether it is over. Whoever gets one waits for it or drops it.
pub trait Antenna {
    fn talk<'t>(&'t mut self, reader: &'t mut dyn radio::Reader) -> Begun<'t, Result<(), NearFault>>;

    fn act<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        guise: &'t Guise,
        card: &'t mut (dyn radio::Card + Send),
    ) -> Begun<'t, NearFault>;
}

struct Lent<'p>(&'p mut dyn Antenna);

impl Near for Lent<'_> {
    async fn talk(&mut self, reader: &mut dyn radio::Reader) -> Result<(), NearFault> {
        self.0.talk(reader).await
    }

    async fn act(&mut self, permit: &impl Permit, guise: &Guise, card: &mut (dyn radio::Card + Send)) -> NearFault {
        self.0.act(permit, guise, card).await
    }
}

pub struct NfcPorts<'p> {
    pub files: Files<'p>,
    pub antenna: &'p mut dyn Antenna,
    pub clock: &'p dyn Clock,
    /// The time of that clock, for the card that the device is.
    pub ticks: &'p dyn Ticks,
    pub random: &'p dyn Random,
}

impl<'p> NfcPorts<'p> {
    pub(crate) fn near(self) -> nfc::Ports<'p, impl Near> {
        let Self { files, antenna, clock, ticks, random } = self;
        nfc::Ports { files, near: Lent(antenna), clock, ticks, random }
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
