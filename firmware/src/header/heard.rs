// SPDX-License-Identifier: GPL-3.0-only

//! What several pins do, edge by edge, for one who reads it when it has time. A pin with a line is told by it. The others
//! share theirs with a key, and TIM17 looks at them instead, again and again.

use core::{
    sync::atomic::{
        AtomicBool, AtomicU16,
        Ordering::{Relaxed, SeqCst},
    },
    task::Waker,
};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    interrupt::{
        self, InterruptExt,
        typelevel::{Handler, TIM1_TRG_COM_TIM17},
    },
    pac,
    peripherals::TIM17,
    rcc,
};
use embassy_sync::waitqueue::AtomicWaker;
use heapless::Deque;
use oxiflipper_header::{Parts, Pin};

use super::{
    Claim, Header, Loose, Refusal,
    edges::{Edges, Line, is_high},
};
use crate::{
    held::Held,
    placed::{Share, Spot},
    sleep,
    turns::close,
};

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub pin: Pin,
    /// What the pin was right after it.
    pub is_high: bool,
    /// By the cycle counter, which goes round every 67 seconds.
    pub at: u32,
}

const ROOM: usize = 128;

static EDGES: Spot<Deque<Edge, ROOM>> = Spot::new();
static WAKER: AtomicWaker = AtomicWaker::new();
/// The pins, by [`bit`], of which an edge had no place. Nothing more comes from them until [`Hears::go_on`], so that no
/// wire can keep the device busy.
static LOST: AtomicU16 = AtomicU16::new(0);
/// The pins at which TIM17 looks, and what they were.
static LOOKED_AT: AtomicU16 = AtomicU16::new(0);
static WERE_HIGH: AtomicU16 = AtomicU16::new(0);
static IS_ON: AtomicBool = AtomicBool::new(false);

const fn bit(pin: Pin) -> u16 {
    1 << pin as u8
}

fn tell(pin: Pin, is_high: bool) {
    let at = DWT::cycle_count();
    if EDGES.with(|edges| edges.push_back(Edge { pin, is_high, at }).is_ok()) != Some(true) {
        LOST.fetch_or(bit(pin), Relaxed);
        if LOOKED_AT.fetch_and(!bit(pin), Relaxed) & bit(pin) == 0 {
            close(pin.line().map(usize::from));
        }
    }
    WAKER.wake();
}

/// The oldest one.
pub fn next() -> Option<Edge> {
    EDGES.with(Deque::pop_front).flatten()
}

/// The same, and it stays.
pub fn first() -> Option<Edge> {
    EDGES.with(|edges| edges.front().copied()).flatten()
}

/// Whether there are so many that somebody has to read them soon.
pub fn is_due() -> bool {
    EDGES.with(|edges| edges.len() >= ROOM / 2) == Some(true)
}

/// Whoever reads them comes back then. Nobody else can wait for them.
pub fn wakes(waker: &Waker) {
    WAKER.register(waker);
}

/// Forgets all of them, for the first pin that somebody hears.
pub fn clear() {
    EDGES.with(Deque::clear);
}

/// One pin that is heard, until this is dropped.
pub struct Hears<'h> {
    line: Option<Line<'h>>,
    pin: Loose<'h>,
    /// When it began, by the cycle counter, until the first edge that is its own.
    since: Option<u32>,
    _edges: Share<Deque<Edge, ROOM>>,
}

impl<'h> Hears<'h> {
    /// `pin` is an input already. Without a line there has to be [`Looks`].
    pub fn new(header: &Header<'h>, pin: Loose<'h>, has_line: bool) -> Result<Self, Refusal> {
        let edges = EDGES.share(Deque::new).ok_or(Refusal::NoRoom)?;
        LOST.fetch_and(!bit(pin.pin()), Relaxed);
        let since = Some(DWT::cycle_count());
        let line = if has_line { Some(Line::new(header, pin.pin(), Edges::Both, tell)?) } else { None };
        let hears = Self { line, pin, since, _edges: edges };
        if hears.line.is_none() {
            hears.look_at();
        }
        Ok(hears)
    }

    pub const fn pin(&self) -> &Loose<'h> {
        &self.pin
    }

    pub const fn needs_looks(&self) -> bool {
        self.line.is_none()
    }

    /// Whether this edge is its own, and not one from who had the pin before.
    pub fn has(&mut self, edge: &Edge) -> bool {
        let now = DWT::cycle_count();
        let is_new = |since| now.wrapping_sub(edge.at) <= now.wrapping_sub(since);
        let is_own = edge.pin == self.pin.pin() && self.since.is_none_or(is_new);
        if is_own {
            self.since = None;
        }
        is_own
    }

    /// Whether edges of it were lost.
    pub fn has_lost(&self) -> bool {
        LOST.load(Relaxed) & bit(self.pin.pin()) != 0
    }

    /// Hears again after [`has_lost`](Self::has_lost), once the ones before that were read.
    pub fn go_on(&self) {
        LOST.fetch_and(!bit(self.pin.pin()), Relaxed);
        match &self.line {
            Some(line) => line.open(),
            None => self.look_at(),
        }
    }

    fn look_at(&self) {
        let pin = self.pin.pin();
        if is_high(pin) {
            WERE_HIGH.fetch_or(bit(pin), Relaxed);
        } else {
            WERE_HIGH.fetch_and(!bit(pin), Relaxed);
        }
        LOOKED_AT.fetch_or(bit(pin), SeqCst);
    }
}

impl Drop for Hears<'_> {
    fn drop(&mut self) {
        LOOKED_AT.fetch_and(!bit(self.pin.pin()), SeqCst);
        self.line = None;
    }
}

/// Looks at the pins that have no line, until this is dropped.
pub struct Looks<'h> {
    _claim: Claim<'h>,
    _awake: Held,
}

impl<'h> Looks<'h> {
    /// Often enough for a sensor whose pulses are as long as 20 µs. It takes about a fifth of the core (Assumed).
    pub const FAST: u16 = 10;
    /// For what a person does, or a chip that has something to say.
    pub const SLOW: u16 = 100;

    pub fn new(header: &Header<'h>) -> Result<Self, Refusal> {
        let claim = header.claim(Parts::TIMER_17)?;
        rcc::enable_and_reset::<TIM17>();
        let timer = pac::TIM17;
        timer.psc().write_value(64 - 1);
        timer.dier().write(|w| w.set_uie(true));
        let looks = Self { _claim: claim, _awake: sleep::stay_awake() };
        looks.every(Self::SLOW);
        timer.cr1().write(|w| w.set_cen(true));
        IS_ON.store(true, SeqCst);
        // SAFETY: its handlers are bound, and share nothing outside of a critical section or an atomic.
        unsafe { interrupt::TIM1_TRG_COM_TIM17.enable() };
        Ok(looks)
    }

    /// In microseconds.
    pub fn every(&self, micros: u16) {
        pac::TIM17.arr().write(|w| w.set_arr(micros - 1));
        // It would go all the way round with a counter that is past the new end.
        pac::TIM17.cnt().write(|w| w.set_cnt(0));
    }
}

impl Drop for Looks<'_> {
    fn drop(&mut self) {
        IS_ON.store(false, SeqCst);
        pac::TIM17.dier().write(|_| {});
        rcc::disable::<TIM17>();
    }
}

/// The handler of its interrupt, which a radio can have as well, at another time.
pub struct Look;

impl Handler<TIM1_TRG_COM_TIM17> for Look {
    unsafe fn on_interrupt() {
        if !IS_ON.load(Relaxed) {
            return;
        }
        pac::TIM17.sr().write(|_| {});
        let mut left = LOOKED_AT.load(Relaxed);
        while left != 0 {
            let place = left.trailing_zeros();
            left &= left - 1;
            let Some(pin) = Pin::ALL.get(place as usize) else { continue };
            let is_high = is_high(*pin);
            if (WERE_HIGH.load(Relaxed) & 1 << place != 0) != is_high {
                WERE_HIGH.fetch_xor(1 << place, Relaxed);
                tell(*pin, is_high);
            }
        }
    }
}
