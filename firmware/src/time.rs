// SPDX-License-Identifier: GPL-3.0-only

//! The time of every task, which LPTIM1 counts from the slow crystal. Embassy has a driver for this timer that can lose an
//! alarm on this chip. The reasons are in docs/architecture/hardware.md.

use core::{
    cell::{Cell, RefCell},
    task::Waker,
};

use embassy_stm32::{
    Peri, interrupt,
    interrupt::InterruptExt,
    pac::{self, lptim::Lptim},
    peripherals, rcc,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time_driver::{Driver, TICK_HZ, time_driver_impl};
use embassy_time_queue_utils::Queue;

const TIMER: Lptim = pac::LPTIM1;
const _: () = assert!(TICK_HZ == 32_768, "a tick is a beat of the slow crystal");

/// The counter goes round in 2^16 ticks, two seconds. An alarm comes at least this often, so that no round is missed.
const HALF_A_ROUND: u64 = 1 << 15;

struct Time {
    /// When the counter was last read, in ticks.
    last: CriticalSectionMutex<Cell<u64>>,
    queue: CriticalSectionMutex<RefCell<Queue>>,
}

time_driver_impl!(static TIME: Time = Time {
    last: CriticalSectionMutex::new(Cell::new(0)),
    queue: CriticalSectionMutex::new(RefCell::new(Queue::new())),
});

/// Nothing may wait for a time before this. The clocks have to be set.
pub fn start(_timer: Peri<'static, peripherals::LPTIM1>) {
    rcc::enable_and_reset::<peripherals::LPTIM1>();
    // Before the timer is on, as this register asks, and never again.
    TIMER.ier().write(|w| w.set_ccie(0, true));
    TIMER.cr().write(|w| w.set_enable(true));
    TIMER.arr().write(|w| w.set_arr(u16::MAX));
    while !TIMER.isr().read().arrok() {}
    TIMER.cr().modify(|w| w.set_cntstrt(true));
    TIME.ring();
    // SAFETY: its handler is below, and shares nothing outside of a critical section.
    unsafe { interrupt::LPTIM1.enable() };
}

#[interrupt]
fn LPTIM1() {
    TIMER.icr().write(|w| w.set_cccf(0, true));
    TIME.ring();
}

impl Time {
    /// Wakes who is due, and sets the alarm for who comes next.
    fn ring(&self) {
        self.queue.lock(|queue| self.set_alarm(&mut queue.borrow_mut()));
    }

    fn set_alarm(&self, queue: &mut Queue) {
        loop {
            let now = self.now();
            let mut at = queue.next_expiration(now).min(now + HALF_A_ROUND);
            // The alarm has to be below the end of the round, so this one comes a tick late.
            if at as u16 == u16::MAX {
                at += 1;
            }
            compare(at as u16);
            // It may have passed on the way.
            if self.now() < at {
                return;
            }
        }
    }
}

impl Driver for Time {
    fn now(&self) -> u64 {
        self.last.lock(|last| {
            let passed = count().wrapping_sub(last.get() as u16);
            last.set(last.get() + u64::from(passed));
            last.get()
        })
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        self.queue.lock(|queue| {
            let mut queue = queue.borrow_mut();
            if queue.schedule_wake(at, waker) {
                self.set_alarm(&mut queue);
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

/// The timer takes a value within two or three ticks, and what happens to one that is written before that is anybody's
/// guess. So this waits for the answer to this value, and not to the one before.
fn compare(value: u16) {
    TIMER.icr().write(|w| w.set_cmpokcf(0, true));
    TIMER.cmp().write(|w| w.set_cmp(value));
    while !TIMER.isr().read().cmpok(0) {}
}
