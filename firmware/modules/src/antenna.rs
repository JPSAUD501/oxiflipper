// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "nfc", feature = "commands"))]

use oxiflipper_nfc::{Card, Reader};
use oxiflipper_ports::{Guise, Near, NearFault, Permit};

use crate::Begun;

/// The antenna for whoever reads cards and writes them. [`Near`] is one long wait with the driver in it, so here the
/// firmware begins that wait in memory of its own, and a part only asks whether it is over. Whoever gets one waits for it
/// or drops it.
pub trait Talks {
    fn talk<'t>(&'t mut self, reader: &'t mut dyn Reader) -> Begun<'t, Result<(), NearFault>>;
}

/// The same while the device is a card.
pub trait Acts {
    fn act<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        guise: &'t Guise,
        card: &'t mut (dyn Card + Send),
    ) -> Begun<'t, NearFault>;
}

/// What a part has of the antenna. Each half takes kilobytes, and no work wants both.
pub enum LentAntenna<'p> {
    Nothing,
    Reader(&'p mut dyn Talks),
    Card(&'p mut dyn Acts),
}

/// Whoever wants a half that is not there hears that nothing goes to the chip.
impl Near for LentAntenna<'_> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        let Self::Reader(antenna) = self else { return Err(NearFault::Bus) };
        antenna.talk(reader).await
    }

    async fn act(&mut self, permit: &impl Permit, guise: &Guise, card: &mut (dyn Card + Send)) -> NearFault {
        let Self::Card(antenna) = self else { return NearFault::Bus };
        antenna.act(permit, guise, card).await
    }
}
