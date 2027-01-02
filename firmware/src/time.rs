// SPDX-License-Identifier: GPL-3.0-only

//! The time of every task, which LPTIM1 counts from the slow crystal. Embassy has a driver for this timer that can lose an
//! alarm on this chip. The reasons, and how to test this one, are in docs/architecture/hardware.md.

use core::{
    cell::RefCell,
    future::Future,
    pin::{Pin, pin},
    task::{Context, Poll, Waker},
};

use embassy_stm32::{
    Peri, interrupt,
    interrupt::InterruptExt,
    pac::{self, lptim::Lptim},
    peripherals, rcc,
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::Instant;
use embassy_time_driver::{Driver, TICK_HZ, time_driver_impl};
use embassy_time_queue_utils::Queue;

const TIMER: Lptim = pac::LPTIM1;
const _: () = assert!(TICK_HZ == 32_768, "a tick is a beat of the slow crystal");

/// The counter goes round in 2^16 ticks, two seconds. An alarm comes at least this often, so that no round is missed.
const HALF_A_ROUND: u64 = 1 << 15;

/// Waits for this to be signalled, and no longer than until that moment. It says whether it was. Most tasks rest like this,
/// so it is one function for all of them and not a part of each.
#[allow(dead_code, reason = "a trial can have no task that rests")]
pub const fn rest(signal: &Signal<CriticalSectionRawMutex, ()>, until: Instant) -> Rest<'_> {
    Rest { signal, until, was_asked: false }
}

#[allow(dead_code, reason = "as above")]
pub struct Rest<'s> {
    signal: &'s Signal<CriticalSectionRawMutex, ()>,
    until: Instant,
    was_asked: bool,
}

impl Future for Rest<'_> {
    type Output = bool;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<bool> {
        if pin!(self.signal.wait()).poll(context).is_ready() {
            return Poll::Ready(true);
        }
        // As with any timer, the others have a turn also when the moment is over by now.
        if core::mem::replace(&mut self.was_asked, true) && Instant::now() >= self.until {
            return Poll::Ready(false);
        }
        embassy_time_driver::schedule_wake(self.until.as_ticks(), context.waker());
        Poll::Pending
    }
}

struct Time(CriticalSectionMutex<RefCell<State>>);

struct State {
    /// When the counter was last read, in ticks.
    last: u64,
    queue: Queue,
    /// The last one that was given to the timer.
    alarm: u64,
    /// The timer has not said yet that it took that alarm. Until then it may not be given another.
    is_on_its_way: bool,
    look: fn(u64),
}

time_driver_impl!(static TIME: Time = Time(CriticalSectionMutex::new(RefCell::new(State {
    last: 0,
    queue: Queue::new(),
    alarm: 0,
    is_on_its_way: false,
    look: |_| {},
}))));

/// The clocks have to be set. Who waits for a time before this gets it from here on. `look` is called with the seconds since
/// the start, in the interrupt of the timer, and so at least once a second.
pub fn start(_timer: Peri<'static, peripherals::LPTIM1>, look: fn(u64)) {
    rcc::enable_and_reset::<peripherals::LPTIM1>();
    // Before the timer is on, as this register asks, and never again.
    TIMER.ier().write(|w| {
        w.set_ccie(0, true);
        w.set_cmpokie(0, true);
    });
    TIMER.cr().write(|w| w.set_enable(true));
    TIMER.arr().write(|w| w.set_arr(u16::MAX));
    while !TIMER.isr().read().arrok() {}
    TIMER.cr().modify(|w| w.set_cntstrt(true));
    TIME.with(|state| {
        // One that was set before the timer was on is lost, and so is the answer to it.
        (state.last, state.alarm, state.is_on_its_way) = (0, 0, false);
        state.look = look;
        state.ring();
    });
    // SAFETY: its handler is below, and shares nothing outside of a critical section.
    unsafe { interrupt::LPTIM1.enable() };
}

/// The alarm rang, or the timer took the one that it was given.
#[interrupt]
fn LPTIM1() {
    let seen = TIMER.isr().read();
    // A flag that is cleared anywhere else, or that has no interrupt, can leave this one on for good (ES0394, 2.11.2).
    TIMER.icr().write(|w| {
        w.set_cccf(0, seen.ccif(0));
        w.set_cmpokcf(0, seen.cmpok(0));
    });
    let (look, now) = TIME.with(|state| {
        state.is_on_its_way &= !seen.cmpok(0);
        state.ring();
        (state.look, state.last)
    });
    look(now / TICK_HZ);
}

impl Time {
    fn with<R>(&self, act: impl FnOnce(&mut State) -> R) -> R {
        self.0.lock(|state| act(&mut state.borrow_mut()))
    }
}

impl State {
    fn now(&mut self) -> u64 {
        let passed = count().wrapping_sub(self.last as u16);
        self.last += u64::from(passed);
        self.last
    }

    /// Wakes who is due, and gives the timer the alarm for who comes next. It never waits for the timer: when it cannot
    /// take one now, its answer to the one before comes back here.
    fn ring(&mut self) {
        let now = self.now();
        let mut next = self.queue.next_expiration(now).min(now + HALF_A_ROUND);
        // The alarm has to be below the end of the round, so this one comes a tick late.
        if next as u16 == u16::MAX {
            next += 1;
        }
        // One that is behind may have passed on its way, and then it does not ring.
        let is_set = now < self.alarm && self.alarm <= next;
        if !is_set && !self.is_on_its_way {
            self.alarm = next;
            self.is_on_its_way = true;
            TIMER.cmp().write(|w| w.set_cmp(next as u16));
        }
    }
}

impl Driver for Time {
    // A copy in each place that asks for the time takes 2 KB.
    #[inline(never)]
    fn now(&self) -> u64 {
        self.with(State::now)
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        self.with(|state| {
            if state.queue.schedule_wake(at, waker) {
                state.ring();
            }
        });
    }
}

/// The counter does not run on the clock of the bus, so a value is only good when it is read twice.
fn count() -> u16 {
    let mut count = TIMER.cnt().read().cnt();
    loop {
        let again = TIMER.cnt().read().cnt();
        if again == count {
            return count;
        }
        count = again;
    }
}
