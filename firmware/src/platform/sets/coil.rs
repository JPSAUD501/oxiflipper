// SPDX-License-Identifier: GPL-3.0-only

//! The antenna of 125 kHz.

use core::marker::PhantomData;

use oxiflipper_ports::Stop;

use super::{Done, Lacks, Rfid, Sets, WithRfid, dma};
use crate::{
    ports::coil::{Parts, RfidCoil},
    signals::Lane,
};

/// A card that turns the phase of the field asks for the most places of the rings: one for each 16 us.
const PLACES: usize = 1024;

pub async fn drive(sets: Sets, stop: &Stop, does: WithRfid<'_>) -> Done {
    let mut space = sets.rings::<PLACES>().ok_or(Lacks::Room)?;
    let mut bench = stop.race(|| sets.shared.bench.take()).await.map_err(|_| Lacks::Turn)?;
    let bench = &mut *bench;
    let lane = Lane::new(dma!(bench, space));
    let parts = Parts {
        timer_1: bench.timer_1.reborrow(),
        timer_2: bench.timer_2.reborrow(),
        out: &mut bench.rfid_out,
        pull: bench.nfc_or_rfid.reborrow(),
        contact: bench.ibutton.reborrow(),
        clock: bench.rfid_carrier.reborrow(),
        comparator: bench.rfid_comparator.reborrow(),
        input: bench.rfid_in.reborrow(),
    };
    let mut coil = RfidCoil::new(parts, &lane);
    let does = does(Rfid { coil: &mut coil, longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
