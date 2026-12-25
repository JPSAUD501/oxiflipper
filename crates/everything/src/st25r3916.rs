// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::hint::black_box;

use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
use oxiflipper_nfc::{Card, Cycles, Reader};
use oxiflipper_st25r3916::{Guise, Line, Load, Moment, Wires};

use crate::{future, wait};

type Radio = oxiflipper_st25r3916::Radio<Part, Part>;
type Reading<'a> = oxiflipper_st25r3916::Reading<'a, Part, Part>;
type Watching<'a> = oxiflipper_st25r3916::Watching<'a, Part, Part>;

pub fn call() {
    resident![Radio];
    keep![start, watch, change, Radio::reading, talk, emulate, drop::<Reading<'_>>, drop::<Watching<'_>>, edges];
    keep![Moment::plus, Moment::minus, Moment::since, Moment::has_reached];
}

fn start(bus: Part, line: Part) {
    future(Radio::start(bus, line));
}

fn watch(radio: &mut Radio) {
    future(radio.watch());
}

fn change(watching: &mut Watching<'_>) {
    future(watching.change());
}

fn talk(reading: &mut Reading<'_>, reader: &mut dyn Reader) {
    future(reading.talk(reader));
}

fn emulate(radio: &mut Radio, guise: &Guise, card: &mut dyn Card, wires: &mut Part) {
    future(radio.emulate(guise, card, wires));
}

fn edges(load: &Load<'_>) {
    crate::iterator(load.edges());
}

/// The bus and the lines, which do as little as the compiler lets them.
struct Part;

impl ErrorType for Part {
    type Error = Infallible;
}

impl SpiDevice for Part {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        black_box(operations);
        Ok(())
    }
}

impl Line for Part {
    fn now(&self) -> Moment {
        black_box(Moment(0))
    }

    async fn rise(&mut self, until: Option<Moment>) -> Option<Moment> {
        wait(until).await
    }

    async fn wait(&mut self, until: Moment) {
        wait(until).await;
    }
}

impl Wires for Part {
    const LEAD: Cycles = Cycles(300);

    fn open(&mut self) {}

    fn close(&mut self) {}

    async fn pause(&mut self, until: Moment) -> Option<Moment> {
        wait(Some(until)).await
    }

    async fn play(&mut self, at: Moment, load: Load<'_>) {
        load.edges().for_each(|edge| {
            black_box(at.plus(edge));
        });
        wait(()).await;
    }
}
