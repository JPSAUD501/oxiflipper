// SPDX-License-Identifier: GPL-3.0-only

//! What gives a job the radio of Sub-GHz, and takes it back.

use core::{cell::OnceCell, future::pending, marker::PhantomData, pin::pin, sync::atomic::AtomicU16};

use embassy_futures::select::{Either3, select3};
use oxiflipper_cc1101::Law;
use oxiflipper_ports::{Copies, Radio, Stop};
use oxiflipper_signal::Pulse;
use oxiflipper_ui::{Ending, oxi::ProblemCode};

use crate::{
    bench::Bench,
    header::owner::{Ask, Loan},
    loader::Doing,
    ports::radio::{
        SubGhz,
        half::Half,
        wire::{DataWire, Outlets},
    },
    radios::{
        outside::{Select, Socket, open_until},
        spi::Wires,
        subghz::inside,
    },
    shared::{Shared, Speaker, Supply},
    signals::{Comparator, Dma, Lane, Pin17, Rings},
    speaker::{Hears, Parts},
    turns::Turn,
};

/// What one job has of the radio. Nothing in it is used before the job has the bench.
pub struct Desk<'d> {
    pub shared: &'static Shared,
    pub rings: Rings<'d>,
    /// What the speaker plays from, for [`on_speaker`](Copies::on_speaker). 512 places are 16 ms.
    pub samples: &'d [AtomicU16],
    pub law: &'d Law,
    /// How the module on the header is wired. Without it a job that asks for the one outside hears that there is none.
    pub module: Option<Select>,
    /// All that the job may ask for in a [`Tuning`](oxiflipper_ports::Tuning).
    pub copies: Copies,
}

/// The radio, for somebody who also has things that are there for longer.
pub struct Lent<'r, 'j> {
    pub radio: &'r mut dyn Radio,
    longer: PhantomData<&'r &'j ()>,
}

/// Begins the job, or gives nothing when that has no memory.
pub type Does<'j> = &'j mut dyn for<'r> FnMut(Lent<'r, 'j>) -> Option<Doing<'r>>;

const BUSY: Ending = Ending::Failed(ProblemCode::Busy);

/// All that somebody else can have. It goes in this order.
struct Mine {
    top: Option<Top>,
    bench: Turn<'static, Bench>,
}

/// What a module on the header is on.
struct Top {
    socket: Socket<'static>,
    supply: Turn<'static, Supply>,
    loan: Loan,
}

impl Mine {
    /// None when somebody else needs a pin of the module more.
    async fn take(shared: &'static Shared, module: Option<Select>) -> Option<Self> {
        let bench = shared.bench.take().await;
        let mut top = None;
        if let Some(select) = module {
            let loan = Ask::new("Sub-GHz", select.pins()).lend().ok()?.await.ok()?;
            let supply = shared.supply.take().await;
            top = Some(Top { socket: Socket::of(&loan, select).ok()?, supply, loan });
        }
        Some(Self { top, bench })
    }
}

/// Waits for the bench and does the job. The radio is at rest and the bench is free as soon as this is over or dropped. It
/// fails when the job did not begin, or could not go on because somebody else needs a pin of the module.
///
/// The job does not wait for the speaker. When somebody else has it, the sound comes in as soon as it is free.
pub async fn lend(desk: Desk<'_>, stop: &Stop, does: Does<'_>) -> Result<Ending, Ending> {
    let Desk { shared, rings, samples, law, module, copies } = desk;
    let Ok(mine) = stop.race(|| Mine::take(shared, module)).await else { return Err(Ending::Stopped) };
    let Mine { mut bench, mut top } = mine.ok_or(BUSY)?;
    let bench = &mut *bench;

    // The speaker comes after the bench, and goes before it: the sound before what it plays with.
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
        let Speaker { pin: silent, timer, dma } = &mut **turn.insert(shared.speaker.take().await);
        let pin = pin.insert(silent.lend()).pin();
        let parts = Parts { timer: timer.reborrow(), pin, dma: dma.reborrow() };
        hears.get_or_init(|| Hears::new(parts, samples)).tend().await
    };

    let lane =
        Lane::new(Dma { first: bench.dma2_channel_1.reborrow(), second: bench.dma2_channel_2.reborrow(), rings });
    let pin_17 = copies.on_pin.then(|| Pin17 {
        pin: bench.ibutton.reborrow(),
        high: bench.dma2_channel_3.reborrow(),
        low: bench.dma2_channel_4.reborrow(),
    });
    let outlets = Outlets { speaker: copies.on_speaker.then_some(&say), pin_17 };
    let wires = Wires {
        spi: bench.spi.reborrow(),
        clock: bench.spi_clock.reborrow(),
        input: bench.spi_in.reborrow(),
        output: bench.spi_out.reborrow(),
    };
    let (timer, data) = (bench.timer_2.reborrow(), bench.subghz_data.reborrow());
    let wire = DataWire::new(timer, data, &lane, &outlets);
    let (bus, comparator, mut outside, loan);
    if let Some(Top { socket, supply, loan: pins }) = &mut top {
        loan = Some(&*pins);
        let other;
        (bus, other) = wires.for_both(socket.bus.wires());
        let opened = open_until(stop, other, &mut socket.select, socket.data.pin(), supply).await;
        let Ok((module, answer)) = opened else { return Err(Ending::Stopped) };
        if answer.is_err() {
            return Err(Ending::Failed(ProblemCode::NotFound));
        }
        comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
        outside = Some(Half::outside(module, wire.beside(socket.data.pin(), &comparator), law));
    } else {
        bus = wires.for_subghz();
        outside = None;
        loan = None;
    }
    let chip = inside(bus, &mut bench.subghz_select, &mut bench.subghz_antenna);
    let mut inside = Half::inside(chip, wire, law);
    let mut radio = SubGhz::new(&mut inside, outside.as_mut(), law);
    let job = does(Lent { radio: &mut radio, longer: PhantomData }).ok_or(BUSY)?;
    let lost = async {
        match loan {
            Some(loan) => loan.lost().await,
            None => pending().await,
        }
    };
    match select3(job, pin!(sound), pin!(lost)).await {
        Either3::First(ending) => Ok(ending),
        Either3::Second(never) => match never {},
        Either3::Third(_) => Err(Ending::Stopped),
    }
}
