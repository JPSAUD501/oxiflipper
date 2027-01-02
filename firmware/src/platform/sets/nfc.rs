// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of 13.56 MHz.

use core::marker::PhantomData;

use oxiflipper_ports::Stop;

use super::{Done, Lacks, Nfc, PLACES, Sets, WithNfc, find_room};
use crate::ports::{antenna::Antenna, near::Parts};

pub async fn drive(sets: Sets, stop: &Stop, does: WithNfc<'_>) -> Done {
    let mut space = sets.rings::<PLACES>().ok_or(Lacks::Room)?;
    let mut bench = sets.bench(stop).await?;
    let parts = Parts::new(&mut bench, space.rings(), sets.random);
    let place = find_room(sets.shelves, || Antenna::place(sets.arena)).ok_or(Lacks::Room)?;
    let mut antenna = Antenna::new(parts, place);
    let does = does(Nfc { antenna: &mut antenna, longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
