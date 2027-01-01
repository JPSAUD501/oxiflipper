// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "ibutton", feature = "commands"))]

use core::convert::Infallible;

use oxiflipper_ports::{Answering, Contact, Ear, Fault, Late, Permit, contact::Pull};
use oxiflipper_signal::Pulse;

use crate::Begun;

/// The pins that a contact key is held to, for a part. Each wait of [`Contact`] has the driver in it, so here the firmware
/// begins it in memory of its own, and a part only asks whether it is over. Whoever gets one waits for it or drops it.
///
/// Whoever has these has a [`Contact`] too, so the works of the area do not know the difference.
pub trait KeyPins {
    fn pull(&mut self, pull: Pull) -> Begun<'_, bool>;

    /// The key answers in an interrupt, with code of the part. So the part stays in memory until this is dropped, which it
    /// does because the work that has it is dropped first.
    fn be<'t>(&'t mut self, permit: &'t dyn Permit, key: &'t mut (dyn Answering + Send)) -> Begun<'t, Infallible>;

    fn talk<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        pulses: &'t mut dyn Iterator<Item = Pulse>,
    ) -> Begun<'t, Result<(), Late>>;

    fn ear(&mut self) -> &mut dyn Ear;

    fn fault(&self) -> Option<Fault>;
}

impl Contact for &mut (dyn KeyPins + '_) {
    async fn pull(&mut self, pull: Pull) -> bool {
        KeyPins::pull(&mut **self, pull).await
    }

    async fn be(&mut self, permit: &dyn Permit, key: &mut (dyn Answering + Send)) -> Infallible {
        KeyPins::be(&mut **self, permit, key).await
    }

    async fn talk(&mut self, permit: &dyn Permit, pulses: &mut dyn Iterator<Item = Pulse>) -> Result<(), Late> {
        KeyPins::talk(&mut **self, permit, pulses).await
    }

    fn ear(&mut self) -> &mut dyn Ear {
        KeyPins::ear(&mut **self)
    }

    fn fault(&self) -> Option<Fault> {
        KeyPins::fault(&**self)
    }
}
