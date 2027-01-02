// SPDX-License-Identifier: GPL-3.0-only

//! The antenna for the parts of the area of cards, whose code comes from the SD card. The waits with the driver in them are
//! made here, and a part only gets one that has begun. What reads a card and what is one are each for itself, because the
//! driver of one is of no use to the other.

use oxiflipper_firmware_modules::{Acts, Begun, Talks};
use oxiflipper_nfc::Card;
use oxiflipper_ports::{Guise, Near, NearFault, Permit};

use super::near::{self, Parts};
use crate::{
    radios::nfc,
    wait_room::{WaitRoom, size},
};

const TALK: usize = size(talk);
const ACT: usize = size(act);

pub struct Reader<'b> {
    near: near::Talker<'b>,
    room: WaitRoom<'b, TALK>,
}

impl<'b> Reader<'b> {
    pub fn new(chip: nfc::Parts<'b>, room: WaitRoom<'b, TALK>) -> Self {
        Self { near: near::Talker::new(chip), room }
    }
}

impl Talks for Reader<'_> {
    fn talk<'t>(&'t mut self, reader: &'t mut dyn oxiflipper_nfc::Reader) -> Begun<'t, Result<(), NearFault>> {
        let Self { near, room } = self;
        room.begin(|| talk(near, reader))
    }
}

async fn talk(near: &mut near::Talker<'_>, reader: &mut dyn oxiflipper_nfc::Reader) -> Result<(), NearFault> {
    near.talk(reader).await
}

/// The device in the place of a card.
pub struct Disguise<'b> {
    near: near::Antenna<'b>,
    room: WaitRoom<'b, ACT>,
}

impl<'b> Disguise<'b> {
    pub fn new(parts: Parts<'b>, room: WaitRoom<'b, ACT>) -> Self {
        Self { near: near::Antenna::new(parts), room }
    }
}

impl Acts for Disguise<'_> {
    fn act<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        guise: &'t Guise,
        card: &'t mut (dyn Card + Send),
    ) -> Begun<'t, NearFault> {
        let Self { near, room } = self;
        room.begin(|| act(near, (permit, guise, card)))
    }
}

type Is<'t> = (&'t dyn Permit, &'t Guise, &'t mut (dyn Card + Send));

async fn act(near: &mut near::Antenna<'_>, (permit, guise, card): Is<'_>) -> NearFault {
    /// [`Near`] knows the type of who allows it, and what comes from a part has none.
    struct Allowed<'t>(&'t dyn Permit);
    impl Permit for Allowed<'_> {}

    near.act(&Allowed(permit), guise, card).await
}
