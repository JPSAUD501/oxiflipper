// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of 13.56 MHz, for whoever reads cards.

use core::marker::PhantomData;

use oxiflipper_firmware_modules::LentAntenna;
use oxiflipper_ports::Stop;

use super::{Done, Lacks, Nfc, Sets, WithNfc, find_room};
use crate::{
    ports::{antenna::Reader, near::chip},
    wait_room::WaitRoom,
};

pub async fn drive(sets: Sets, stop: &Stop, does: WithNfc<'_>) -> Done {
    let mut bench = sets.bench(stop).await?;
    let room = find_room(sets.shelves, || WaitRoom::new(sets.arena)).ok_or(Lacks::Room)?;
    let mut reader = Reader::new(chip(&mut bench), room);
    let does = does(Nfc { antenna: LentAntenna::Reader(&mut reader), longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
