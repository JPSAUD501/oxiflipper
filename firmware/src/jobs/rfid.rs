// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_area_rfid::{self as area, Found, Ports, Work};
use oxiflipper_ports::{Files, Random, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Permit;

use crate::{
    ports::{
        clock::Ticking,
        coil::{Parts, RfidCoil},
    },
    shared::Shared,
    signals::{Dma, Lane, Rings},
};

/// How many places its [`Rings`] have. A card that turns the phase of the field asks for the most: one for each 16 us.
pub const PLACES: usize = 1024;

/// What the device has for a work, beside its drivers.
pub struct Lent<'t> {
    pub files: Files<'t>,
    pub random: &'t dyn Random,
    /// The one of the order.
    pub permit: Option<&'t Permit>,
}

/// Does one work of the area with the code of this part, from the moment that it is its turn. The field is off and all
/// rests again when this is dropped.
pub async fn work(
    part: u8,
    work: &Work,
    lent: Lent<'_>,
    shared: &'static Shared,
    rings: &mut Rings<'static>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Ok(mut bench) = stop.race(|| shared.bench.take()).await else { return Ok(()) };
    let bench = &mut *bench;
    let lane = Lane::new(Dma {
        first: bench.dma2_channel_1.reborrow(),
        second: bench.dma2_channel_2.reborrow(),
        rings: rings.reborrow(),
    });
    let mut coil = RfidCoil::new(
        Parts {
            timer_1: bench.timer_1.reborrow(),
            timer_2: bench.timer_2.reborrow(),
            out: &mut bench.rfid_out,
            pull: bench.nfc_or_rfid.reborrow(),
            contact: bench.ibutton.reborrow(),
            clock: bench.rfid_carrier.reborrow(),
            comparator: bench.rfid_comparator.reborrow(),
            input: bench.rfid_in.reborrow(),
        },
        &lane,
    );
    let Lent { files, random, permit } = lent;
    let ports = Ports { files, coil: &mut coil, clock: &Ticking, random, permit };
    match part {
        0 => area::work(work, ports, stop, tell).await,
        1 => area::work_copying(work, ports, stop, tell).await,
        _ => area::work_tools(work, ports, stop, tell).await,
    }
}
