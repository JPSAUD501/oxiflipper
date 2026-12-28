// SPDX-License-Identifier: GPL-3.0-only

use core::{convert::Infallible, pin::pin};

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embassy_time::Timer;
use oxiflipper_nfc::{Card, Frame, Reader, Reply};
use oxiflipper_ports::{Guise, Near, NearFault, Permit, Random};
use oxiflipper_st25r3916::{self as chip, Fault};

use crate::{
    header::scope,
    radios::{
        nfc::{self, Clock, Nfc, nfc},
        nfc_card::{self, Wires},
    },
    urgent::Urgent,
};

/// What the antenna takes of the device.
pub struct Parts<'b> {
    pub chip: nfc::Parts<'b>,
    pub wires: nfc_card::Parts<'b>,
    pub urgent: &'b mut Urgent,
    pub random: &'b dyn Random,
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

impl Near for Antenna<'_> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.nfc.reading().talk(reader).await.map_err(why)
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

const fn why(fault: Fault) -> NearFault {
    match fault {
        Fault::Bus => NearFault::Bus,
        Fault::WrongChip => NearFault::WrongChip,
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
