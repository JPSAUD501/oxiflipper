// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "diagnostics"))]

use oxiflipper_area_diagnostics::job::{Ports, ReachPorts};
pub use oxiflipper_area_diagnostics::{Diagnostics, job as diagnostics};
use oxiflipper_ports::{
    Card, Clock, Ear, Emitter,
    bench::{Air, Body, Cable, Coil, Inside, Reader},
};

pub struct DiagnosticsPorts<'p> {
    pub clock: &'p dyn Clock,
    pub inside: &'p dyn Inside,
    pub body: &'p mut dyn Body,
    pub card: &'p dyn Card,
    pub air: &'p mut dyn Air,
    pub coil: &'p mut dyn Coil,
    pub cable: &'p mut dyn Cable,
    pub reader: &'p mut dyn Reader,
    /// The infrared receiver.
    pub ear: &'p mut dyn Ear,
    /// Pin 2, with the carrier of infrared.
    pub pin: &'p mut dyn Emitter,
}

impl<'p> DiagnosticsPorts<'p> {
    pub(crate) fn own(self) -> Ports<'p> {
        let Self { clock, inside, body, card, .. } = self;
        Ports { clock, inside, body, card }
    }

    pub(crate) fn reach(self) -> ReachPorts<'p> {
        let Self { clock, inside, air, coil, cable, reader, ear, pin, .. } = self;
        ReachPorts { clock, inside, air, coil, cable, reader, ear, pin }
    }
}
