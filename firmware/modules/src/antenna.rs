// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "nfc", feature = "commands"))]

use oxiflipper_nfc::{Card, Reader};
use oxiflipper_ports::{Guise, Near, NearFault, Permit};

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

/// What a part has of it.
pub struct LentAntenna<'p>(pub &'p mut dyn Antenna);

impl Near for LentAntenna<'_> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.0.talk(reader).await
    }

    async fn act(&mut self, permit: &impl Permit, guise: &Guise, card: &mut (dyn Card + Send)) -> NearFault {
        self.0.act(permit, guise, card).await
    }
}
