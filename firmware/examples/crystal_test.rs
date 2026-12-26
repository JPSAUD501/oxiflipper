// SPDX-License-Identifier: GPL-3.0-only

//! Starts the clocks and the date as the firmware does, and says what came of it. scripts/crystal-test/run.py runs it in
//! the emulator, stops the slow crystal there, and says whether the device went on without it.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
    pac::{RCC, RTC},
};
use embassy_time::Timer;
use oxiflipper_services::{
    calendar::{Stamp, seconds},
    kept::{System, register},
};
use panic_probe as _;

#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/time.rs"]
mod time;

/// Nothing rings here.
mod feedback {
    pub fn ring() {}
    pub fn hush() {}
}

/// In the place of the light, which only a task can turn on: what it was told to say.
mod light {
    use core::sync::atomic::Ordering::Relaxed;

    use oxiflipper_design::{Color, Pattern};

    pub fn say(pattern: Option<Pattern>) {
        let is_red = pattern.is_some_and(|pattern| pattern.color == Color::Red);
        super::REPORT.is_red.store(is_red.into(), Relaxed);
    }

    pub fn alarm(_: Option<bool>) {}
    pub async fn blink(_: u64) {}
}

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How often it looked at the date since the start.
    looks: AtomicU32,
    is_exact: AtomicU32,
    /// What was kept had to be put back.
    was_saved: AtomicU32,
    is_red: AtomicU32,
    /// How long the clocks took to start, in beats of the 4 MHz that the chip has until then.
    start: AtomicU32,
    /// Since 2000.
    seconds: AtomicU32,
    system: AtomicU32,
    /// How the beats of a second are divided.
    rate: AtomicU32,
    /// Beats of the core in 32,768 of the time of the tasks.
    tasks: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi crystal test",
    looks: AtomicU32::new(0),
    is_exact: AtomicU32::new(0),
    was_saved: AtomicU32::new(0),
    is_red: AtomicU32::new(0),
    start: AtomicU32::new(0),
    seconds: AtomicU32::new(0),
    system: AtomicU32::new(0),
    rate: AtomicU32::new(0),
    tasks: AtomicU32::new(0),
};

/// The device goes for the left hand, which is what upstream keeps there too.
const LEFT_HANDED: System = System(1 << 12);
const NOON: Stamp = Stamp { year: 2026, month: 6, day: 15, hour: 12, minute: 0, second: 0 };

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = defmt::unwrap!(cortex_m::Peripherals::take());
    core.DCB.enable_trace();
    core.DWT.set_cycle_count(0);
    core.DWT.enable_cycle_counter();
    let (p, saved) = clock::start();
    REPORT.start.store(core.DWT.cyccnt.read(), Relaxed);
    REPORT.was_saved.store(saved.is_some().into(), Relaxed);
    // As `crash.rs` does. Until then the start is the one after the power came, which does not watch the slow crystal.
    RCC.csr().modify(|w| w.set_rmvf(true));
    RCC.csr().modify(|w| w.set_rmvf(false));
    time::start(p.LPTIM1, |_| {});
    calendar::start(p.RTC, saved);
    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(look()));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn look() {
    if calendar::now().year == 2000 {
        calendar::set(NOON);
        calendar::keep(register::SYSTEM, LEFT_HANDED.0);
    }
    REPORT.is_exact.store(clock::is_exact().into(), Relaxed);
    REPORT.rate.store(RTC.prer().read().0, Relaxed);
    REPORT.system.store(calendar::system().0, Relaxed);
    loop {
        let before = cortex_m::peripheral::DWT::cycle_count();
        Timer::after_ticks(32_768).await;
        REPORT.tasks.store(cortex_m::peripheral::DWT::cycle_count().wrapping_sub(before), Relaxed);
        REPORT.seconds.store(seconds(calendar::now()).unwrap_or_default(), Relaxed);
        REPORT.looks.fetch_add(1, Relaxed);
    }
}
