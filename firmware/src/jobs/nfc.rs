// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_nfc::{self as area, Found, Held, Ports, Work};
use oxiflipper_nfc::{Card, Reader};
use oxiflipper_ports::{Files, Guise, Near, NearFault, Permit as Allows, Pool, Stop};
use oxiflipper_ui::{Ending, Permit, Work as _};

use crate::{
    ports::{
        clock::Ticking,
        near::{Antenna, Parts},
    },
    radios::{nfc, nfc_card, spi::Wires},
    shared::Shared,
    signals::{Dma, Rings},
};

/// How many places its [`Rings`] have. The pauses of a reader of ISO15693 take 10 ms to fill them.
pub const PLACES: usize = 512;

/// What the task that runs the jobs lends to one of them.
pub struct Lent<'a> {
    pub shared: &'static Shared,
    pub rings: &'a mut Rings<'static>,
    pub random: &'static Pool,
    pub files: Files<'a>,
    /// The room of its area.
    pub held: &'a mut Held,
}

/// Does one work of the area, from the moment that it is its turn. The antenna rests again when this is dropped.
///
/// `permit` is that of the order, and `stop` and `tell` are of the job.
pub async fn work(work: &Work, permit: Option<&Permit>, lent: Lent<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let Lent { shared, rings, random, files, held } = lent;
    let mut turn = None;
    if work.needs() != Needs::NOTHING {
        let Ok(bench) = stop.race(|| shared.bench.take()).await else { return Ending::Stopped };
        turn = Some(bench);
    }
    let mut near = Reach(turn.as_deref_mut().map(|bench| {
        Antenna::new(Parts {
            chip: nfc::Parts {
                wires: Wires {
                    spi: bench.spi.reborrow(),
                    clock: bench.spi_clock.reborrow(),
                    input: bench.spi_in.reborrow(),
                    output: bench.spi_out.reborrow(),
                },
                select: &mut bench.nfc_select,
                interrupt: bench.nfc_or_rfid.reborrow(),
                line: bench.line_2.reborrow(),
                line_interrupt: &mut bench.line_2_interrupt,
                rise: &bench.line_2_rise,
            },
            wires: nfc_card::Parts {
                timer: bench.timer_2.reborrow(),
                dma: Dma {
                    first: bench.dma2_channel_1.reborrow(),
                    second: bench.dma2_channel_2.reborrow(),
                    rings: rings.reborrow(),
                },
                rise: &bench.line_2_rise,
            },
            urgent: &mut bench.urgent,
            random,
        })
    }));
    let ports = Ports { files, near: &mut near, clock: &Ticking, ticks: &Ticking, random };
    area::work_whole(work, permit, ports, held, stop, tell).await
}

/// The antenna, for a work that needs it. One that only reads files does not wait for whoever has it.
struct Reach<'b>(Option<Antenna<'b>>);

impl Near for Reach<'_> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.0.as_mut().ok_or(NearFault::Bus)?.talk(reader).await
    }

    async fn act(&mut self, permit: &impl Allows, guise: &Guise, card: &mut (dyn Card + Send)) -> NearFault {
        match &mut self.0 {
            Some(antenna) => antenna.act(permit, guise, card).await,
            None => NearFault::Bus,
        }
    }
}
