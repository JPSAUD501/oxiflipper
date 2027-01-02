// SPDX-License-Identifier: GPL-3.0-only

use core::{convert::Infallible, pin::pin};

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embassy_time::Timer;
use oxiflipper_nfc::{Card, Frame, Reader, Reply, Technology};
use oxiflipper_ports::{Field, Guise, Near, NearFault, Permit, Random, Reach};
use oxiflipper_st25r3916::{self as chip, Fault, Reading};

use crate::{
    bench::Bench,
    header::scope,
    radios::{
        nfc::{self, Clock, Nfc, Rises, nfc},
        nfc_card::{self, Wires},
        spi::{self, Selected},
    },
    signals::{Dma, Rings},
    urgent::Urgent,
};

/// What the antenna takes of the device.
pub struct Parts<'b> {
    pub chip: nfc::Parts<'b>,
    pub wires: nfc_card::Parts<'b>,
    pub urgent: &'b mut Urgent,
    pub random: &'b dyn Random,
}

/// The chip itself, which is all that it takes to read a card.
macro_rules! chip {
    ($bench:expr) => {
        nfc::Parts {
            wires: spi::Wires {
                spi: $bench.spi.reborrow(),
                clock: $bench.spi_clock.reborrow(),
                input: $bench.spi_in.reborrow(),
                output: $bench.spi_out.reborrow(),
            },
            select: &mut $bench.nfc_select,
            interrupt: $bench.nfc_or_rfid.reborrow(),
            line: $bench.line_2.reborrow(),
            line_interrupt: &mut $bench.line_2_interrupt,
            rise: &$bench.line_2_rise,
        }
    };
}

pub fn chip(bench: &mut Bench) -> nfc::Parts<'_> {
    chip!(bench)
}

impl<'b> Parts<'b> {
    /// For as long as somebody has the bench.
    pub fn new(bench: &'b mut Bench, rings: Rings<'b>, random: &'b dyn Random) -> Self {
        Self {
            chip: chip!(bench),
            wires: nfc_card::Parts {
                timer: bench.timer_2.reborrow(),
                dma: Dma { first: bench.dma2_channel_1.reborrow(), second: bench.dma2_channel_2.reborrow(), rings },
                rise: &bench.line_2_rise,
            },
            urgent: &mut bench.urgent,
            random,
        }
    }
}

/// The radio of cards, for one job. The next job makes a new one, which sets the chip up for the battery as it is then.
pub struct Antenna<'b> {
    nfc: Nfc<'b>,
    wires: Wires<'b>,
    urgent: &'b mut Urgent,
    random: &'b dyn Random,
}

impl<'b> Antenna<'b> {
    pub fn new(parts: Parts<'b>) -> Self {
        let Parts { chip, wires, urgent, random } = parts;
        let clock = Clock::new();
        Self { nfc: nfc(chip, clock), wires: Wires::new(wires, clock), urgent, random }
    }
}

/// The same for whoever only reads cards, which takes no more than the chip.
pub struct Talker<'b>(Nfc<'b>);

impl<'b> Talker<'b> {
    pub fn new(chip: nfc::Parts<'b>) -> Self {
        Self(nfc(chip, Clock::new()))
    }

    pub async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        talk(&mut self.0, reader).await
    }
}

async fn talk(nfc: &mut Nfc<'_>, reader: &mut dyn Reader) -> Result<(), NearFault> {
    nfc.reading().talk(reader).await.map_err(why)
}

impl Near for Antenna<'_> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        talk(&mut self.nfc, reader).await
    }

    async fn act(&mut self, _permit: &impl Permit, guise: &Guise, card: &mut (dyn Card + Send)) -> NearFault {
        let guise = match *guise {
            Guise::A(identity) => chip::Guise::A(identity),
            Guise::F { system, number, abilities } => chip::Guise::F { system, number, abilities },
            Guise::V => chip::Guise::V,
        };
        let numbers = Numbers::new();
        let mut card = Stirred { card, numbers: &numbers };
        if let Some(number) = draw(self.random) {
            card.card.stir(number);
        }
        let copy = scope::Played::new();
        self.wires.copy(copy.is_some());
        // An answer cannot wait for a task, so all of it goes on in an interrupt. This only waits, and keeps it in numbers.
        let work = pin!(self.nfc.emulate(&guise, &mut card, &mut self.wires));
        match select(self.urgent.run(work), keep(&numbers, self.random)).await {
            Either::First(Err(fault)) => why(fault),
        }
    }
}

/// The same radio for one that is never a card.
pub struct Reads<'b>(Nfc<'b>);

impl<'b> Reads<'b> {
    /// For as long as somebody has the bench.
    pub fn new(bench: &'b mut Bench) -> Self {
        Self(nfc(chip!(bench), Clock::new()))
    }
}

impl<'b> Reach for Reads<'b> {
    type Field<'a>
        = Lit<'a, 'b>
    where
        Self: 'a;

    fn field(&mut self) -> Lit<'_, 'b> {
        Lit(self.0.reading())
    }

    async fn watch(&mut self, hear: &mut dyn FnMut(bool)) -> NearFault {
        let watch = async {
            let mut watching = self.0.watch().await?;
            loop {
                hear(watching.change().await?);
            }
        };
        let result: Result<Infallible, Fault> = watch.await;
        match result {
            Err(fault) => why(fault),
        }
    }
}

/// The field that the chip makes, until this goes.
pub struct Lit<'a, 'b>(Reading<'a, Selected<'b>, Rises<'b>>);

impl Field for Lit<'_, '_> {
    async fn on(&mut self, technology: Technology) -> Result<(), NearFault> {
        self.0.on(technology).await.map_err(why)
    }

    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.0.talk(reader).await.map_err(why)
    }
}

const fn why(fault: Fault) -> NearFault {
    match fault {
        Fault::Bus => NearFault::Bus,
        Fault::WrongChip(_) => NearFault::WrongChip,
        Fault::Oscillator => NearFault::Oscillator,
        Fault::Stuck => NearFault::Stuck,
    }
}

/// Random numbers on their way to the interrupt, which cannot ask the port for one.
type Numbers = Channel<CriticalSectionRawMutex, u64, 2>;

fn draw(random: &dyn Random) -> Option<u64> {
    let mut bytes = [0; 8];
    random.fill(&mut bytes).ok().map(|()| u64::from_le_bytes(bytes))
}

/// Has the next ones ready before the card needs them.
async fn keep(numbers: &Numbers, random: &dyn Random) -> Infallible {
    loop {
        match draw(random) {
            Some(number) => numbers.send(number).await,
            // More come by themselves.
            None => Timer::after_millis(10).await,
        }
    }
}

/// A card that gets new random numbers in time. When there is none ready, it goes on from the last ones.
struct Stirred<'a> {
    card: &'a mut (dyn Card + Send),
    numbers: &'a Numbers,
}

impl Stirred<'_> {
    fn stir(&mut self) {
        if let Ok(number) = self.numbers.try_receive() {
            self.card.stir(number);
        }
    }
}

impl Card for Stirred<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.card.heard(frame)
    }

    fn answered(&mut self, question: &Frame) {
        self.card.answered(question);
    }

    fn chosen(&mut self) {
        self.stir();
        self.card.chosen();
    }

    fn field_lost(&mut self) {
        self.card.field_lost();
        self.stir();
    }
}
