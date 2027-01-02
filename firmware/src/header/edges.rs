// SPDX-License-Identifier: GPL-3.0-only

//! The lines that tell when a pin changes. Six pins of the header have one; the others share theirs with a key.

use core::{cell::Cell, mem::transmute, ptr::NonNull};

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

use super::{Claim, Header, Refusal, Wire, place, port, wire};
use crate::{held::Held, interrupts::hurry, sleep, turns::close};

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

/// What runs for a line. What it is lent can be in memory that code from the card has, and so can the code.
#[derive(Clone, Copy)]
enum Runs {
    Alone(Code),
    On(fn(NonNull<()>, Pin, bool), NonNull<()>),
}

// SAFETY: what it works on is `Sync`, or it would not be here.
unsafe impl Send for Runs {}

type Codes = [Option<(Pin, Runs)>; NUMBERS.len()];

static CODES: CriticalSectionMutex<Cell<Codes>> = CriticalSectionMutex::new(Cell::new([None; NUMBERS.len()]));

/// The number of a line, and what runs for it. That forgets the edge by itself.
type Urgent = (u8, fn());

/// The line that cannot wait for a look at all the others.
static URGENT: CriticalSectionMutex<Cell<Option<Urgent>>> = CriticalSectionMutex::new(Cell::new(None));

/// The handler of the lines of this interrupt that are the header's.
pub struct Told;

impl<I: Interrupt> Handler<I> for Told {
    unsafe fn on_interrupt() {
        let mut now = pac::EXTI.pr(0).read().0 & pac::EXTI.cpu(0).imr(0).read().0 & BITS;
        if let Some((number, code)) = URGENT.lock(|urgent| urgent.get())
            && now & 1 << number != 0
        {
            code();
            now &= !(1 << number);
        }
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
                match code {
                    Runs::Alone(code) => code(pin, is_high(pin)),
                    Runs::On(code, on) => code(on, pin, is_high(pin)),
                }
            }
        }
    }
}

/// Whether the pin is high now, whoever has it. An analog one reads low.
pub fn is_high(pin: Pin) -> bool {
    let (port, number) = port(pin);
    port.idr().read().0 & 1 << number != 0
}

/// The code runs with each edge until this is dropped.
pub struct Line<'h> {
    pin: Pin,
    number: u8,
    _claim: Claim<'h>,
}

impl<'h> Line<'h> {
    pub fn new(header: &Header<'h>, pin: Pin, edges: Edges, code: Code) -> Result<Self, Refusal> {
        Self::runs(header, pin, edges, Runs::Alone(code))
    }

    /// The same for code that works on something of its own.
    ///
    /// # Safety
    /// What this gives is dropped before what it is lent goes, and never forgotten.
    unsafe fn lent<T: Sync>(
        header: &Header<'h>,
        pin: Pin,
        edges: Edges,
        on: &T,
        code: fn(&T, Pin, bool),
    ) -> Result<Self, Refusal> {
        // SAFETY: a reference and a pointer that is never null are the same for a call.
        let code = unsafe { transmute::<fn(&T, Pin, bool), fn(NonNull<()>, Pin, bool)>(code) };
        Self::runs(header, pin, edges, Runs::On(code, NonNull::from(on).cast()))
    }

    fn runs(header: &Header<'h>, pin: Pin, edges: Edges, code: Runs) -> Result<Self, Refusal> {
        let line = Self::closed(header, pin, edges, false)?;
        CODES.lock(|codes| {
            let mut all = codes.get();
            if let Some(slot) = NUMBERS.into_iter().position(|other| other == line.number) {
                all[slot] = Some((pin, code));
            }
            codes.set(all);
        });
        line.open();
        Ok(line)
    }

    /// One whose code can wait for no longer than a microsecond, for both edges. It is as urgent as the alarm of TIM1. There
    /// is one at a time, and its code has to forget the edge.
    pub fn urgent(header: &Header<'h>, pin: Pin, code: fn()) -> Result<Self, Refusal> {
        if URGENT.lock(|urgent| urgent.get()).is_some() {
            return Err(Refusal::InUse);
        }
        let line = Self::closed(header, pin, Edges::Both, true)?;
        URGENT.lock(|urgent| urgent.set(Some((line.number, code))));
        line.open();
        Ok(line)
    }

    fn closed(header: &Header<'h>, pin: Pin, edges: Edges, is_urgent: bool) -> Result<Self, Refusal> {
        let number = pin.line().ok_or(Refusal::Unable)?;
        let claim = header.claim(Parts::line(number))?;
        close([number.into()]);
        hurry(vector(number), is_urgent);
        listen(place(pin) / 16, number, edges);
        Ok(Self { pin, number, _claim: claim })
    }

    /// Lets it tell again, for a line that its code closed because there were too many.
    pub fn open(&self) {
        open(1 << self.number);
    }
}

/// What the line with this number tells once it is open: these edges of that pin of this port.
pub fn listen(port: u8, number: u8, edges: Edges) {
    let bit = 1 << number;
    // The keys and the header are in the same registers.
    cortex_m::interrupt::free(|_| {
        pac::SYSCFG.exticr(usize::from(number / 4)).modify(|w| w.set_exti(usize::from(number % 4), port));
        let set = |lines: pac::common::Reg<Lines, pac::common::RW>, is_on: bool| {
            lines.modify(|w| w.0 = if is_on { w.0 | bit } else { w.0 & !bit });
        };
        set(pac::EXTI.rtsr(0), edges != Edges::Falling);
        set(pac::EXTI.ftsr(0), edges != Edges::Rising);
    });
    // SAFETY: its handlers are bound in `interrupts.rs`, and share nothing outside of a critical section.
    unsafe { vector(number).enable() };
}

/// These lines tell from here on. What came before is forgotten.
pub fn open(lines: u32) {
    cortex_m::interrupt::free(|_| {
        pac::EXTI.pr(0).write_value(Lines(lines));
        pac::EXTI.cpu(0).imr(0).modify(|w| w.0 |= lines);
    });
}

const fn vector(number: u8) -> interrupt::Interrupt {
    match number {
        0 => interrupt::EXTI0,
        1 => interrupt::EXTI1,
        2 => interrupt::EXTI2,
        3 => interrupt::EXTI3,
        4 => interrupt::EXTI4,
        5..=9 => interrupt::EXTI9_5,
        _ => interrupt::EXTI15_10,
    }
}

impl Drop for Line<'_> {
    fn drop(&mut self) {
        close([self.number.into()]);
        hurry(vector(self.number), false);
        CODES.lock(|codes| codes.set(codes.get().map(|code| code.filter(|&(pin, _)| pin != self.pin))));
        URGENT.lock(|urgent| urgent.set(urgent.get().filter(|&(number, _)| number != self.number)));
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

/// What the interrupts of a [`Watch`] leave for it.
pub struct News {
    changes: Channel<CriticalSectionRawMutex, Change, PLACES>,
    /// The lines that are closed because there was no place. That also keeps a pin that never rests from taking all the
    /// time of the device.
    full: CriticalSectionMutex<Cell<u16>>,
}

impl News {
    pub const fn new() -> Self {
        Self { changes: Channel::new(), full: CriticalSectionMutex::new(Cell::new(0)) }
    }

    fn tell(&self, pin: Pin, is_high: bool) {
        if self.changes.try_send(Change::To { pin, is_high, at: now() }).is_err()
            && let Some(number) = pin.line()
        {
            close([number.into()]);
            self.full.lock(|full| full.set(full.get() | 1 << number));
        }
    }
}

/// The changes of some pins, in the order in which they came.
pub struct Watch<'h> {
    header: Header<'h>,
    news: &'h News,
    pins: [Option<(Line<'h>, Wire, Claim<'h>)>; NUMBERS.len()],
    _claim: Claim<'h>,
    /// A chip that wakes up first is late for the time of a change.
    _awake: Held,
}

impl<'h> Watch<'h> {
    /// There is one at a time, for as many pins as one likes.
    ///
    /// # Safety
    /// It is dropped and never forgotten, or the interrupts go on with what is no longer there.
    pub unsafe fn new(header: &Header<'h>, news: &'h News) -> Result<Self, Refusal> {
        let claim = header.claim(Parts::CHANGES)?;
        news.changes.clear();
        news.full.lock(|full| full.set(0));
        let pins = [const { None }; NUMBERS.len()];
        Ok(Self { header: *header, news, pins, _claim: claim, _awake: sleep::stay_awake() })
    }

    pub fn add(&mut self, pin: Pin, pull: Pull, edges: Edges) -> Result<(), Refusal> {
        let number = pin.line().ok_or(Refusal::Unable)?;
        let claim = self.header.claim(Parts::pin(pin))?;
        let mut wire = wire(pin);
        wire.set_as_input(pull);
        // SAFETY: this has the line, and whoever made this drops it.
        let line = unsafe { Line::lent(&self.header, pin, edges, self.news, News::tell) }?;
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
        if self.news.changes.is_empty() {
            for (line, ..) in self.pins.iter().flatten() {
                let bit = 1 << line.number;
                let was_full = self.news.full.lock(|full| {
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
        self.news.changes.receive().await
    }
}
