// SPDX-License-Identifier: GPL-3.0-only

//! 1-Wire, as far as it is about the pin: when it is low, and what it is at which moment. What that means is for who asks:
//! a key, a thermometer, or something that pretends to be one.

use core::cell::{Cell, RefCell};

use cortex_m::peripheral::DWT;
use embassy_futures::yield_now;
use embassy_stm32::gpio::{Level, Pull};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::Timer;
use oxiflipper_header::Pin;

use super::{
    Header, Loose, Refusal,
    edges::{Edges, Line},
};

/// Beats of the core in a microsecond.
const MICROSECOND: u32 = 64;
/// The most for which nothing else may run, in microseconds. See docs/architecture/hardware.md.
const ALONE: u32 = 20;
/// A rest that is longer than this is left to the clock of the tasks, which is late by up to a tenth of a millisecond.
const LONG: u32 = 200;

/// We ask, on any pin.
pub struct Asks<'h> {
    pin: Loose<'h>,
}

impl<'h> Asks<'h> {
    pub fn new(header: &'h Header<'_>, pin: Pin) -> Result<Self, Refusal> {
        let mut pin = header.pin(pin)?;
        pin.drive_open(Level::High, Pull::Up);
        Ok(Self { pin })
    }

    /// Holds the wire low for `low` microseconds, looks at it `look` microseconds after it let go, and leaves it alone for
    /// `rest` more. Says whether the wire was high at the look. Between two of these everybody else has their turn, which
    /// 1-Wire does not mind.
    pub async fn slot(&mut self, low: u32, look: u32, rest: u32) -> bool {
        // In a short one, a device that hears a microsecond more takes a one for a zero.
        let is_high = if low + look <= ALONE {
            cortex_m::interrupt::free(|_| self.pull_and_look(low, look))
        } else {
            self.pull_and_look(low, look)
        };
        if rest > LONG {
            Timer::after_micros(rest.into()).await;
        } else {
            wait(DWT::cycle_count(), rest);
            yield_now().await;
        }
        is_high
    }

    fn pull_and_look(&mut self, low: u32, look: u32) -> bool {
        let start = DWT::cycle_count();
        self.pin.set(Level::Low);
        wait(start, low);
        self.pin.set(Level::High);
        wait(start, low + look);
        self.pin.level() == Level::High
    }

    /// Feeds a device over the wire while it works, such as one that writes. The wire is held high.
    pub fn feed(&mut self, is_on: bool) {
        if is_on {
            self.pin.drive(Level::High);
        } else {
            self.pin.drive_open(Level::High, Pull::Up);
        }
    }
}

fn wait(start: u32, microseconds: u32) {
    while DWT::cycle_count().wrapping_sub(start) < microseconds * MICROSECOND {}
}

/// Somebody else asks, and this answers. It runs in the interrupt of the pin, at the edges that the other side makes.
pub trait Answers: Send {
    /// The other side pulled the wire low. For how many microseconds to hold it low as well, or `None` to leave it alone.
    fn fell(&mut self) -> Option<u32>;
    /// It let go again, after this many microseconds.
    fn rose(&mut self, low: u32) -> Option<Presence>;
}

/// How one says that it is there, in microseconds.
#[derive(Clone, Copy)]
pub struct Presence {
    pub after: u32,
    pub low: u32,
}

type Answering = RefCell<Option<&'static mut dyn Answers>>;

static ANSWERING: CriticalSectionMutex<Answering> = CriticalSectionMutex::new(RefCell::new(None));
/// When the wire fell, by the cycle counter.
static FELL: CriticalSectionMutex<Cell<Option<u32>>> = CriticalSectionMutex::new(Cell::new(None));

/// We answer, on the contact of the iButton, until this is dropped.
pub struct Answerer<'h> {
    _line: Line<'h>,
    _pin: Loose<'h>,
}

impl<'h> Answerer<'h> {
    pub fn new(header: &'h Header<'_>, device: &'static mut dyn Answers) -> Result<Self, Refusal> {
        let mut pin = header.pin(Pin::OneWire)?;
        // The other side has the pull.
        pin.drive_open(Level::High, Pull::None);
        FELL.lock(|fell| fell.set(None));
        ANSWERING.lock(|answering| *answering.borrow_mut() = Some(device));
        let line = Line::new(header, Pin::OneWire, Edges::Both, on_edge)?;
        Ok(Self { _line: line, _pin: pin })
    }
}

impl Drop for Answerer<'_> {
    fn drop(&mut self) {
        // The line is closed after this, and finds nobody.
        ANSWERING.lock(|answering| answering.borrow_mut().take());
    }
}

/// The answer to a slot has to start within microseconds, so it is made right here. Nothing that is as urgent works at the
/// same time, because all of that is on the bench too.
fn on_edge(pin: Pin, is_high: bool) {
    let now = DWT::cycle_count();
    let ask = |ask: &dyn Fn(&mut dyn Answers) -> Option<Presence>| {
        ANSWERING.lock(|answering| answering.borrow_mut().as_mut().and_then(|device| ask(*device)))
    };
    let hold = if is_high {
        FELL.lock(|fell| fell.take())
            .map(|fell| now.wrapping_sub(fell) / MICROSECOND)
            .and_then(|low| ask(&|device| device.rose(low)))
    } else {
        FELL.lock(|fell| fell.set(Some(now)));
        ask(&|device| device.fell().map(|low| Presence { after: 0, low }))
    };
    let Some(hold) = hold else { return };
    wait(now, hold.after);
    super::set(pin, Level::Low);
    wait(now, hold.after + hold.low);
    super::set(pin, Level::High);
    // Those were our own edges. A wire that is still low is the other side's, and its rise is yet to come.
    super::edges::forget(pin);
    if is_high || super::edges::is_high(pin) {
        FELL.lock(|fell| fell.set(None));
    }
}
