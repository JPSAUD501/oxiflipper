// SPDX-License-Identifier: GPL-3.0-only

//! Chips, the air between them, and a clock that jumps to whatever comes next.

#![allow(dead_code, unused_imports, reason = "each test uses another part of it")]

mod air;
mod chip;
mod people;

use std::cell::RefCell;
use std::convert::Infallible;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
use oxiflipper_nfc::Cycles;
use oxiflipper_st25r3916::{Line, Load, Moment, Radio, Wires};

pub use air::{Echo, World};
pub use chip::{Chip, OSCILLATOR, Said, as_bits};
pub use people::{Answers, Script, beside, bytes, frame, meet, pass, text};

pub type Shared = Rc<RefCell<World>>;

/// One of the chips, as its driver sees it.
#[derive(Clone)]
pub struct Door {
    pub world: Shared,
    pub who: usize,
}

pub fn world() -> Shared {
    Rc::new(RefCell::new(World::new()))
}

/// Another chip in the same air.
pub fn chip(world: &Shared) -> Door {
    let who = world.borrow_mut().add_chip();
    Door { world: world.clone(), who }
}

pub fn started(door: &Door) -> Radio<Door, Door> {
    let mut radio = Radio::new(door.clone(), door.clone());
    run(&door.world, pin!(radio.start()), &mut []).expect("it starts");
    radio
}

impl Door {
    pub fn with<T>(&self, look: impl FnOnce(&mut Chip) -> T) -> T {
        look(&mut self.world.borrow_mut().chips[self.who])
    }

    pub fn is_at_rest(&self) -> bool {
        self.with(|chip| chip.registers[chip::OPERATION] == 0 && !chip.is_transparent)
            && self.world.borrow().open_wires.is_none()
    }

    fn poll(&self, until: Moment, is_there: impl Fn(&mut World) -> Option<u64>) -> Poll<Option<Moment>> {
        let world = &mut *self.world.borrow_mut();
        if let Some(at) = is_there(world) {
            return Poll::Ready(Some(Moment(at as u32)));
        }
        if world.moment().has_reached(until) {
            return Poll::Ready(None);
        }
        world.wake_at(until);
        Poll::Pending
    }
}

impl ErrorType for Door {
    type Error = Infallible;
}

impl SpiDevice for Door {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Infallible> {
        let mut sent = Vec::new();
        let mut got: &mut [u8] = &mut [];
        for operation in operations {
            match operation {
                Operation::Write(bytes) => sent.extend_from_slice(bytes),
                Operation::Read(bytes) => got = bytes,
                _ => panic!("the driver has no use for this"),
            }
        }
        self.world.borrow_mut().transfer(self.who, &sent, got);
        Ok(())
    }
}

impl Line for Door {
    type Rise = Moment;

    fn now(&self) -> Moment {
        self.world.borrow().moment()
    }

    async fn rise(&mut self, until: Moment) -> Option<Moment> {
        poll_fn(|_| self.poll(until, |world| world.chips[self.who].high_since())).await
    }

    fn moment(&self, rise: Moment) -> Moment {
        rise
    }

    async fn wait(&mut self, until: Moment) {
        poll_fn(|_| self.poll(until, |_| None)).await;
    }
}

impl Wires for Door {
    const LEAD: Cycles = Cycles::micros(20);

    fn open(&mut self) {
        let world = &mut *self.world.borrow_mut();
        assert!(world.chips[self.who].is_transparent && world.open_wires.is_none());
        world.open_wires = Some((self.who, world.now));
    }

    fn close(&mut self) {
        self.world.borrow_mut().open_wires.take().expect("they are open");
    }

    async fn pause(&mut self, until: Moment) -> Option<Moment> {
        poll_fn(|_| self.poll(until, World::next_pause)).await
    }

    async fn play(&mut self, at: Moment, load: Load<'_>) {
        let end = self.world.borrow_mut().play(self.who, at, edges(&load));
        self.wait(end).await;
    }
}

/// The moments at which the data line changes, counted from the start of the answer.
fn edges(load: &Load<'_>) -> Vec<u32> {
    let (half, pulse) = (load.half_length().0, load.pulse().0);
    let loaded = (0..).map_while(|at| load.half(at)).zip(0..).filter(|(is_loaded, _)| *is_loaded);
    loaded.flat_map(|(_, at)| (0..half / pulse).map(move |edge| at * half + edge * pulse)).collect()
}

type Task<'a> = Pin<&'a mut dyn Future<Output = ()>>;

/// Polls the first one until it is done, and the others beside it.
pub fn run<T>(world: &Shared, mut first: Pin<&mut impl Future<Output = T>>, others: &mut [Task<'_>]) -> T {
    loop {
        if let Some(done) = step(world, first.as_mut(), others) {
            return done;
        }
    }
}

/// Polls each one once, and goes to the next moment at which something happens.
pub fn step<T>(world: &Shared, first: Pin<&mut impl Future<Output = T>>, others: &mut [Task<'_>]) -> Option<T> {
    let context = &mut Context::from_waker(Waker::noop());
    if let Poll::Ready(done) = first.poll(context) {
        return Some(done);
    }
    for other in others {
        assert!(other.as_mut().poll(context).is_pending(), "the others never end");
    }
    world.borrow_mut().go_on();
    None
}
