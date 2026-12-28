// SPDX-License-Identifier: GPL-3.0-only

//! What gives a job the radio of Sub-GHz, and takes it back.

use core::{
    cell::OnceCell,
    future::pending,
    pin::pin,
    sync::atomic::{AtomicU16, AtomicU32},
};

use embassy_futures::select::{Either, select};
use oxiflipper_cc1101::Law;
use oxiflipper_ports::{Copies, Radio};
use oxiflipper_signal::Pulse;

use crate::{
    bench::Bench,
    ports::radio::{
        SubGhz,
        half::Half,
        wire::{DataWire, Outlets},
    },
    radios::{spi::Wires, subghz::inside},
    shared::Speaker,
    signals::{Dma, Lane, Pin17, Rings},
    speaker::{Hears, Parts},
    turns::Turns,
};

/// Lends the radio to one job at a time. The task that runs the jobs has one, because its memory is what a DMA that
/// nobody stopped would still write to.
pub struct Desk {
    rings: Rings<'static>,
    samples: &'static [AtomicU16; 512],
}

impl Desk {
    pub fn new(edges: &'static mut [[AtomicU32; 512]; 2], samples: &'static mut [AtomicU16; 512]) -> Self {
        Self { rings: Rings::new(edges), samples }
    }

    /// Waits for the bench and does the job. The radio is at rest and the bench is free as soon as this is over or
    /// dropped. `copies` is all that the job may ask for in a [`Tuning`](oxiflipper_ports::Tuning).
    ///
    /// It is the chip inside. For a module on the header there is [`outside`](crate::radios::outside), which nobody lends to
    /// a job yet, so a job that asks for the one outside hears that there is none.
    ///
    /// The job does not wait for the speaker. When somebody else has it, the sound comes in as soon as it is free.
    pub async fn lend<T>(
        &mut self,
        bench: &Turns<Bench>,
        speaker: &Turns<Speaker>,
        law: &Law,
        copies: Copies,
        job: impl AsyncFnOnce(&mut dyn Radio) -> T,
    ) -> T {
        let samples = self.samples;
        // First the bench, and then the speaker. In this order they also go: the sound before what it plays with.
        let mut bench = bench.take().await;
        let bench = &mut *bench;
        let (mut turn, mut pin) = (None, None);
        let hears = OnceCell::new();
        let say = |pulse: Pulse| {
            if let Some(hears) = hears.get() {
                Hears::hear(hears, pulse);
            }
        };
        let sound = async {
            if !copies.on_speaker {
                return pending().await;
            }
            let Speaker { pin: silent, timer, dma } = &mut **turn.insert(speaker.take().await);
            let pin = pin.insert(silent.lend()).pin();
            let parts = Parts { timer: timer.reborrow(), pin, dma: dma.reborrow() };
            hears.get_or_init(|| Hears::new(parts, samples)).tend().await
        };

        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: self.rings.reborrow(),
        });
        let pin_17 = copies.on_pin.then(|| Pin17 {
            pin: bench.ibutton.reborrow(),
            high: bench.dma2_channel_3.reborrow(),
            low: bench.dma2_channel_4.reborrow(),
        });
        let outlets = Outlets { speaker: copies.on_speaker.then_some(&say), pin_17 };
        let wire = DataWire::new(bench.timer_2.reborrow(), bench.subghz_data.reborrow(), &lane, &outlets);
        let wires = Wires {
            spi: bench.spi.reborrow(),
            clock: bench.spi_clock.reborrow(),
            input: bench.spi_in.reborrow(),
            output: bench.spi_out.reborrow(),
        };
        let chip = inside(wires.for_subghz(), &mut bench.subghz_select, &mut bench.subghz_antenna);
        let mut half = Half::new("inside", chip, wire, law);
        let mut radio = SubGhz::new(&mut half, None, law);
        match select(pin!(job(&mut radio)), pin!(sound)).await {
            Either::First(done) => done,
            Either::Second(never) => match never {},
        }
    }
}
