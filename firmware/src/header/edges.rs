// SPDX-License-Identifier: GPL-3.0-only

//! The lines that tell when a pin of the header changes. Six pins have one; the others share theirs with a key.

use core::cell::Cell;

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    gpio::Pull,
    interrupt::{
        self, InterruptExt,
        typelevel::{Handler, Interrupt},
    },
    pac::{self, exti::regs::Lines},
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    channel::Channel,
};
use embassy_time::Instant;
use oxiflipper_header::{Moment, Parts, Pin};

use super::{Claim, Header, Refusal, Wire, place, wire};
use crate::{held::Held, sleep, turns::close};

const NUMBERS: [u8; 6] = Parts::LINES;
/// The same, as the registers have them.
const BITS: u32 = {
    let (mut bits, mut at) = (0, 0);
    while at < NUMBERS.len() {
        bits |= 1 << NUMBERS[at];
        at += 1;
    }
    bits
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    Rising,
    Falling,
    Both,
}

/// Runs in the interrupt, with whether the pin is high now.
type Code = fn(Pin, bool);

type Codes = [Option<(Pin, Code)>; NUMBERS.len()];

static CODES: CriticalSectionMutex<Cell<Codes>> = CriticalSectionMutex::new(Cell::new([None; NUMBERS.len()]));

/// The handler of the lines of this interrupt that are the header's.
pub struct Told;

impl<I: Interrupt> Handler<I> for Told {
    unsafe fn on_interrupt() {
        let now = pac::EXTI.pr(0).read().0 & pac::EXTI.cpu(0).imr(0).read().0 & BITS;
        // That of the NFC chip is over by now, because its handler is the first of the two, and its reader waits.
        if now == 0 {
            return;
        }
        let codes = CODES.lock(|codes| codes.get());
        for (number, code) in NUMBERS.into_iter().zip(codes) {
            // One without code here is somebody else's, such as the one of the NFC chip.
            if let Some((pin, code)) = code
                && now & 1 << number != 0
            {
                // First, so that a change after the look at the pin comes back here.
                pac::EXTI.pr(0).write_value(Lines(1 << number));
                code(pin, is_high(pin));
            }
        }
    }
}

/// Whether the pin is high now, whoever has it. An analog one reads low.
pub fn is_high(pin: Pin) -> bool {
    let place = usize::from(place(pin));
    let port = [pac::GPIOA, pac::GPIOB, pac::GPIOC][place / 16];
    port.idr().read().0 & 1 << (place % 16) != 0
}

/// The code runs with each edge until this is dropped.
pub struct Line<'h> {
    pin: Pin,
    number: u8,
    _claim: Claim<'h>,
}

impl<'h> Line<'h> {
    pub fn new(header: &Header<'h>, pin: Pin, edges: Edges, code: Code) -> Result<Self, Refusal> {
        let number = pin.line().ok_or(Refusal::Unable)?;
        let claim = header.claim(Parts::line(number))?;
        let bit = 1 << number;
        close([number.into()]);
        cortex_m::interrupt::free(|_| {
            // The keys are in the same registers.
            let port = place(pin) / 16;
            pac::SYSCFG.exticr(usize::from(number / 4)).modify(|w| w.set_exti(usize::from(number % 4), port));
            let set = |lines: pac::common::Reg<Lines, pac::common::RW>, is_on: bool| {
                lines.modify(|w| w.0 = if is_on { w.0 | bit } else { w.0 & !bit });
            };
            set(pac::EXTI.rtsr(0), edges != Edges::Falling);
            set(pac::EXTI.ftsr(0), edges != Edges::Rising);
        });
        CODES.lock(|codes| {
            let mut all = codes.get();
            if let Some(slot) = NUMBERS.into_iter().position(|other| other == number) {
                all[slot] = Some((pin, code));
            }
            codes.set(all);
        });
        let line = Self { pin, number, _claim: claim };
        line.open();
        let vector = match number {
            0 => interrupt::EXTI0,
            1 => interrupt::EXTI1,
            2 => interrupt::EXTI2,
            4 => interrupt::EXTI4,
            7 => interrupt::EXTI9_5,
            _ => interrupt::EXTI15_10,
        };
        // SAFETY: its handlers are bound, and share nothing outside of a critical section.
        unsafe { vector.enable() };
        Ok(line)
    }

    /// Lets it tell again, for a line that its code closed because there were too many.
    pub fn open(&self) {
        open(self.number);
    }
}

fn open(number: u8) {
    cortex_m::interrupt::free(|_| {
        pac::EXTI.pr(0).write_value(Lines(1 << number));
        pac::EXTI.cpu(0).imr(0).modify(|w| w.0 |= 1 << number);
    });
}

/// What this pin did until now makes no interrupt any more.
pub(super) fn forget(pin: Pin) {
    if let Some(number) = pin.line() {
        pac::EXTI.pr(0).write_value(Lines(1 << number));
    }
}

impl Drop for Line<'_> {
    fn drop(&mut self) {
        close([self.number.into()]);
        CODES.lock(|codes| codes.set(codes.get().map(|code| code.filter(|&(pin, _)| pin != self.pin))));
    }
}

/// The time to the microsecond, for as long as one likes.
pub fn now() -> Moment {
    cortex_m::interrupt::free(|_| Moment { ticks: Instant::now().as_ticks(), beats: DWT::cycle_count() })
}

#[derive(Clone, Copy, Debug)]
pub enum Change {
    /// What the pin was right after it changed. Two at once can look the same: it was back by then.
    To { pin: Pin, is_high: bool, at: Moment },
    /// They came faster than somebody read them. The ones of this pin until now are lost.
    Missed(Pin),
}

/// How many can wait to be read.
const PLACES: usize = 64;

static CHANGES: Channel<CriticalSectionRawMutex, Change, PLACES> = Channel::new();
/// The lines that are closed because there was no place. That also keeps a pin that never rests from taking all the time
/// of the device.
static FULL: CriticalSectionMutex<Cell<u16>> = CriticalSectionMutex::new(Cell::new(0));

fn tell(pin: Pin, is_high: bool) {
    if CHANGES.try_send(Change::To { pin, is_high, at: now() }).is_err()
        && let Some(number) = pin.line()
    {
        close([number.into()]);
        FULL.lock(|full| full.set(full.get() | 1 << number));
    }
}

/// The changes of some pins, in the order in which they came.
pub struct Watch<'h> {
    header: Header<'h>,
    pins: [Option<(Line<'h>, Wire, Claim<'h>)>; NUMBERS.len()],
    _claim: Claim<'h>,
    /// A chip that wakes up first is late for the time of a change.
    _awake: Held,
}

impl<'h> Watch<'h> {
    /// There is one at a time, for as many pins as one likes.
    pub fn new(header: &Header<'h>) -> Result<Self, Refusal> {
        let claim = header.claim(Parts::CHANGES)?;
        CHANGES.clear();
        FULL.lock(|full| full.set(0));
        Ok(Self { header: *header, pins: [const { None }; NUMBERS.len()], _claim: claim, _awake: sleep::stay_awake() })
    }

    pub fn add(&mut self, pin: Pin, pull: Pull, edges: Edges) -> Result<(), Refusal> {
        let number = pin.line().ok_or(Refusal::Unable)?;
        let claim = self.header.claim(Parts::pin(pin))?;
        let mut wire = wire(pin);
        wire.set_as_input(pull);
        let line = Line::new(&self.header, pin, edges, tell)?;
        if let Some(place) = NUMBERS.into_iter().position(|other| other == number) {
            self.pins[place] = Some((line, wire, claim));
        }
        Ok(())
    }

    /// Changes of it that came before this can still be read.
    pub fn remove(&mut self, pin: Pin) {
        for place in &mut self.pins {
            if place.as_ref().is_some_and(|(line, ..)| line.pin == pin) {
                *place = None;
            }
        }
    }

    pub async fn next(&mut self) -> Change {
        // What came before the place ran out is still good, so that comes first.
        if CHANGES.is_empty() {
            for (line, ..) in self.pins.iter().flatten() {
                let bit = 1 << line.number;
                let was_full = FULL.lock(|full| {
                    let old = full.get();
                    full.set(old & !bit);
                    old & bit != 0
                });
                if was_full {
                    line.open();
                    return Change::Missed(line.pin);
                }
            }
        }
        CHANGES.receive().await
    }
}
