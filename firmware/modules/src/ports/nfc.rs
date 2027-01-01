// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "nfc"))]

pub use oxiflipper_area_nfc::{self as nfc, Nfc};
use oxiflipper_nfc::{Card, Reader};
use oxiflipper_ports::{Clock, Files, Guise, Near, NearFault, Permit, Random, Ticks};

use crate::Begun;

/// The antenna for cards. [`Near`] is one long wait with the driver in it, so here the firmware begins that wait in memory
/// of its own, and a part only asks whether it is over. Whoever gets one waits for it or drops it.
pub trait Antenna {
    fn talk<'t>(&'t mut self, reader: &'t mut dyn Reader) -> Begun<'t, Result<(), NearFault>>;

    fn act<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        guise: &'t Guise,
        card: &'t mut (dyn Card + Send),
    ) -> Begun<'t, NearFault>;
}

struct Lent<'p>(&'p mut dyn Antenna);

impl Near for Lent<'_> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.0.talk(reader).await
    }

    async fn act(&mut self, permit: &impl Permit, guise: &Guise, card: &mut (dyn Card + Send)) -> NearFault {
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
