// SPDX-License-Identifier: GPL-3.0-only

//! Hears what others say on I2C, on the lines of C0 and C1. The device only looks at the pins.

use core::{
    cell::{Cell, RefCell},
    hint::black_box,
    task::Waker,
};

use embassy_stm32::{gpio::Pull, pac};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    channel::Channel,
    waitqueue::AtomicWaker,
};
use oxiflipper_header::{Pin, Said, Spy};

use super::{
    Header, Loose, Refusal,
    edges::{Edges, Line, is_high},
};
use crate::{held::Held, sleep, turns::close};

const CLOCK: Pin = Pin::C0;
const DATA: Pin = Pin::C1;

/// At 100 kHz this is more than 20 ms of a bus that never rests.
const ROOM: usize = 256;
/// So many edges at most between two calls of [`Spies::go_on`], so that a bus that is too fast leaves the core to others.
/// Every 10 ms this is 250,000 in a second, and about a third of the core (Assumed).
const MOST: u16 = 2_500;

static SAID: Channel<CriticalSectionRawMutex, Said, ROOM> = Channel::new();
static WAKER: AtomicWaker = AtomicWaker::new();
static SPY: CriticalSectionMutex<RefCell<Spy>> = CriticalSectionMutex::new(RefCell::new(Spy::new()));
/// How many edges there still may be, and none after something was missed.
static LEFT: CriticalSectionMutex<Cell<u16>> = CriticalSectionMutex::new(Cell::new(0));

/// For whoever starts an app. An interrupt writes to these, so they are in the firmware even where all that hears is in a
/// [piece](crate::piece).
pub fn stays() {
    black_box((&SAID, &WAKER, &SPY, &LEFT));
}

fn on_edge(hear: impl FnOnce(&mut Spy) -> Option<Said>, was_missed: bool) {
    let left = LEFT.lock(|left| {
        left.set(left.get().saturating_sub(1));
        left.get()
    });
    let said = SPY.lock(|spy| hear(&mut spy.borrow_mut()));
    if left == 0 || was_missed || said.is_some_and(|said| SAID.try_send(said).is_err()) {
        LEFT.lock(|left| left.set(0));
        close([0, 1]);
    }
    if said.is_some() || left == 0 {
        WAKER.wake();
    }
}

fn on_clock(_: Pin, is_high_yet: bool) {
    // One that is low again was too short to look at the data.
    on_edge(|spy| spy.clock(is_high(DATA)), !is_high_yet);
}

fn on_data(_: Pin, is_high_now: bool) {
    // A clock whose rise still waits for its turn was low when the data changed.
    let is_rise_new = pac::EXTI.pr(0).read().0 & 1 != 0;
    on_edge(|spy| if is_high(CLOCK) && !is_rise_new { spy.data(is_high_now) } else { None }, false);
}

/// It hears until this is dropped.
pub struct Spies<'h> {
    clock: Line<'h>,
    data: Line<'h>,
    _pins: [Loose<'h>; 2],
    _awake: Held,
}

impl<'h> Spies<'h> {
    pub fn new(header: &Header<'h>) -> Result<Self, Refusal> {
        let mut pins = [header.pin(CLOCK)?, header.pin(DATA)?];
        for pin in &mut pins {
            // The bus has pulls of its own.
            pin.hear(Pull::None);
        }
        SAID.clear();
        SPY.lock(|spy| spy.borrow_mut().begin_anew());
        LEFT.lock(|left| left.set(MOST));
        let clock = Line::new(header, CLOCK, Edges::Rising, on_clock)?;
        let data = Line::new(header, DATA, Edges::Both, on_data)?;
        Ok(Self { clock, data, _pins: pins, _awake: sleep::stay_awake() })
    }

    /// Lets it hear for as long as until the next call, which is in 10 ms. Says whether something was missed.
    pub fn go_on(&self) -> bool {
        let was_missed = LEFT.lock(|left| left.replace(MOST)) == 0;
        if was_missed {
            SPY.lock(|spy| spy.borrow_mut().begin_anew());
            self.clock.open();
            self.data.open();
        }
        was_missed
    }

    pub fn next(&self) -> Option<Said> {
        SAID.try_receive().ok()
    }

    pub fn is_silent(&self) -> bool {
        SAID.is_empty()
    }

    pub fn wakes(&self, waker: &Waker) {
        WAKER.register(waker);
    }
}
