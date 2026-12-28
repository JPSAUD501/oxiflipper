// SPDX-License-Identifier: GPL-3.0-only

//! The pins for an iButton for the commands of the cable, whose code comes from the SD card.

use core::convert::Infallible;

use oxiflipper_firmware_modules::{Begun, Contacts};
use oxiflipper_ports::{
    Answering, Contact, Ear, Fault, Late, Permit,
    contact::{Hold, Pull},
};
use oxiflipper_signal::Pulse;

use super::{
    contact::IButton,
    waits::{Place, largest, size_of_wait},
};
use crate::arena::Arena;

pub struct Touch<'b> {
    contact: IButton<'b>,
    place: Place<'b, ROOM>,
}

impl<'b> Touch<'b> {
    /// None when there is no memory for a wait.
    pub fn new(contact: IButton<'b>, arena: &'b Arena) -> Option<Self> {
        Some(Self { contact, place: Place::new(arena)? })
    }
}

impl Contacts for Touch<'_> {
    fn pull(&mut self, what: Pull) -> Begun<'_, bool> {
        let Self { contact, place } = self;
        place.begin(|| pull(contact, what))
    }

    fn be<'t>(&'t mut self, permit: &'t dyn Permit, key: &'t mut (dyn Answering + Send)) -> Begun<'t, Infallible> {
        let Self { contact, place } = self;
        place.begin(|| be(contact, (permit, key)))
    }

    fn talk<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        pulses: &'t mut dyn Iterator<Item = Pulse>,
    ) -> Begun<'t, Result<(), Late>> {
        let Self { contact, place } = self;
        place.begin(|| talk(contact, (permit, pulses)))
    }

    fn ear(&mut self) -> &mut dyn Ear {
        self.contact.ear()
    }

    fn fault(&self) -> Option<Fault> {
        self.contact.fault()
    }
}

/// What the largest of the three waits takes.
const ROOM: usize = largest(&[size_of_wait(pull), size_of_wait(be), size_of_wait(talk)]);

async fn pull(contact: &mut IButton<'_>, what: Pull) -> bool {
    contact.pull(what).await
}

async fn be(contact: &mut IButton<'_>, (permit, key): (&dyn Permit, &mut (dyn Answering + Send))) -> Infallible {
    contact.be(&Allowed(permit), &mut Key(key)).await
}

async fn talk(
    contact: &mut IButton<'_>,
    (permit, mut pulses): (&dyn Permit, &mut dyn Iterator<Item = Pulse>),
) -> Result<(), Late> {
    contact.talk(&Allowed(permit), &mut pulses).await
}

/// [`Contact`] knows the types of who allows it and of the key, and what comes from a part has none.
struct Allowed<'t>(&'t dyn Permit);

impl Permit for Allowed<'_> {}

struct Key<'t>(&'t mut (dyn Answering + Send));

impl Answering for Key<'_> {
    fn answer(&self) -> Option<u32> {
        self.0.answer()
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        self.0.rose(low)
    }

    fn is_fast(&self) -> bool {
        self.0.is_fast()
    }
}
