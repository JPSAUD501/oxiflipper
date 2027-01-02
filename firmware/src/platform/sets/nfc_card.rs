// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of 13.56 MHz, while the device is a card. What its reader says and what it answers is in the rings.

use core::marker::PhantomData;

use oxiflipper_firmware_modules::LentAntenna;
use oxiflipper_ports::Stop;

use super::{Done, Lacks, Nfc, PLACES, Sets, WithNfc, find_room};
use crate::{
    ports::{antenna::Disguise, near::Parts},
    wait_room::WaitRoom,
};

pub async fn drive(sets: Sets, stop: &Stop, does: WithNfc<'_>) -> Done {
    let mut space = sets.rings::<PLACES>().ok_or(Lacks::Room)?;
    let mut bench = sets.bench(stop).await?;
    let parts = Parts::new(&mut bench, space.rings(), sets.random);
    let room = find_room(sets.shelves, || WaitRoom::new(sets.arena)).ok_or(Lacks::Room)?;
    let mut disguise = Disguise::new(parts, room);
    let does = does(Nfc { antenna: LentAntenna::Card(&mut disguise), longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
