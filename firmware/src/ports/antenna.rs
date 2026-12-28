// SPDX-License-Identifier: GPL-3.0-only

//! The antenna for the parts of the area of cards, whose code comes from the SD card. The waits with the driver in them are
//! made here, and a part only gets one that has begun.

use oxiflipper_firmware_modules::{Antenna as Lends, Begun};
use oxiflipper_nfc::{Card, Reader};
use oxiflipper_ports::{Guise, Near, NearFault, Permit};

use super::{
    near::{self, Parts},
    waits::{Place, largest, size_of_wait},
};
use crate::arena::Arena;

pub struct Antenna<'b> {
    near: near::Antenna<'b>,
    place: Place<'b, ROOM>,
}

impl<'b> Antenna<'b> {
    /// None when there is no memory for a wait, so that nobody finds that out with a card on the back.
    pub fn new(parts: Parts<'b>, arena: &'b Arena) -> Option<Self> {
        Some(Self { near: near::Antenna::new(parts), place: Place::new(arena)? })
    }
}

impl Lends for Antenna<'_> {
    fn talk<'t>(&'t mut self, reader: &'t mut dyn Reader) -> Begun<'t, Result<(), NearFault>> {
        let Self { near, place } = self;
        place.begin(|| talk(near, reader))
    }

    fn act<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        guise: &'t Guise,
        card: &'t mut (dyn Card + Send),
    ) -> Begun<'t, NearFault> {
        let Self { near, place } = self;
        place.begin(|| act(near, (permit, guise, card)))
    }
}

type Disguise<'t> = (&'t dyn Permit, &'t Guise, &'t mut (dyn Card + Send));

async fn talk(near: &mut near::Antenna<'_>, reader: &mut dyn Reader) -> Result<(), NearFault> {
    near.talk(reader).await
}

async fn act(near: &mut near::Antenna<'_>, (permit, guise, card): Disguise<'_>) -> NearFault {
    /// [`Near`] knows the type of who allows it, and what comes from a part has none.
    struct Allowed<'t>(&'t dyn Permit);
    impl Permit for Allowed<'_> {}

    near.act(&Allowed(permit), guise, card).await
}

/// What the larger of the two waits takes.
const ROOM: usize = largest(&[size_of_wait(talk), size_of_wait(act)]);
