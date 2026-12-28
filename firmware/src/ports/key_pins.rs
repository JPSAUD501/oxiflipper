// SPDX-License-Identifier: GPL-3.0-only

//! The pins of a contact key for the parts of the area of iButton, whose code comes from the SD card.

use core::convert::Infallible;

use oxiflipper_firmware_modules::{Begun, KeyPins as Lends};
use oxiflipper_ports::{Answering, Contact, Ear, Fault, Late, Permit, contact::Pull};
use oxiflipper_signal::Pulse;

use super::contact::IButton;
use crate::{
    arena::Arena,
    wait_room::{WaitRoom, larger, size},
};

pub struct KeyPins<'b> {
    contact: IButton<'b>,
    room: WaitRoom<'b, LARGEST>,
}

/// What the largest of the three waits takes.
const LARGEST: usize = larger(size(pull), larger(size(be), size(talk)));

impl<'b> KeyPins<'b> {
    /// None when there is no memory for a wait.
    pub fn new(contact: IButton<'b>, arena: &'b Arena) -> Option<Self> {
        Some(Self { contact, room: WaitRoom::new(arena)? })
    }
}

impl Lends for KeyPins<'_> {
    fn pull(&mut self, how: Pull) -> Begun<'_, bool> {
        let Self { contact, room } = self;
        room.begin(|| pull(contact, how))
    }

    fn be<'t>(&'t mut self, permit: &'t dyn Permit, key: &'t mut (dyn Answering + Send)) -> Begun<'t, Infallible> {
        let Self { contact, room } = self;
        room.begin(|| be(contact, (permit, key)))
    }

    fn talk<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        pulses: &'t mut dyn Iterator<Item = Pulse>,
    ) -> Begun<'t, Result<(), Late>> {
        let Self { contact, room } = self;
        room.begin(|| talk(contact, (permit, pulses)))
    }

    fn ear(&mut self) -> &mut dyn Ear {
        self.contact.ear()
    }

    fn fault(&self) -> Option<Fault> {
        self.contact.fault()
    }
}

async fn pull(contact: &mut IButton<'_>, how: Pull) -> bool {
    contact.pull(how).await
}

async fn be(contact: &mut IButton<'_>, (permit, key): (&dyn Permit, &mut (dyn Answering + Send))) -> Infallible {
    contact.be(permit, key).await
}

type Said<'t> = (&'t dyn Permit, &'t mut dyn Iterator<Item = Pulse>);

async fn talk(contact: &mut IButton<'_>, (permit, pulses): Said<'_>) -> Result<(), Late> {
    contact.talk(permit, pulses).await
}
