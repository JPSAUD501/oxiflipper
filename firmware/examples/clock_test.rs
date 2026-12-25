// SPDX-License-Identifier: GPL-3.0-only

//! Puts the clock of the firmware on trial: alarms at random, alarms that overtake one another, alarms where the counter
//! goes round, and long times with none. scripts/clock-test/run.py runs it in the emulator, and says if it held.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::select;
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
    pac::{TIM2, TIM17},
    peripherals, rcc,
};
use embassy_time::{Duration, Instant, TICK_HZ, Timer};
use panic_probe as _;

#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[expect(dead_code, reason = "only who writes the flash looks at one that it does not take")]
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/time.rs"]
mod time;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Since the start, by the clock on trial.
    seconds: AtomicU32,
    /// How often the clock was read, and how often it said less than before.
    reads: AtomicU32,
    steps_back: AtomicU32,
    /// The most that it was off from TIM2, in microseconds.
    furthest: AtomicU32,
    /// How many alarms there were, how many of all came too early, and how late the latest was, in ticks.
    alarms: AtomicU32,
    early: AtomicU32,
    latest: AtomicU32,
    /// The ones where the counter goes round, and the latest of them.
    round_alarms: AtomicU32,
    round_latest: AtomicU32,
    /// The longest that another interrupt had to wait, in beats of the core.
    longest_wait: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi clock test 1",
    seconds: AtomicU32::new(0),
    reads: AtomicU32::new(0),
    steps_back: AtomicU32::new(0),
    furthest: AtomicU32::new(0),
    alarms: AtomicU32::new(0),
    early: AtomicU32::new(0),
    latest: AtomicU32::new(0),
    round_alarms: AtomicU32::new(0),
    round_latest: AtomicU32::new(0),
    longest_wait: AtomicU32::new(0),
};

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (peripherals, _) = clock::start();
    start_the_judges();
    time::start(peripherals.LPTIM1, |_| {});
    TIM2.cr1().write(|w| w.set_cen(true));

    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(at_random()));
    spawner.spawn(defmt::unwrap!(overtaking()));
    spawner.spawn(defmt::unwrap!(around()));

    let mut last = 0;
    loop {
        let before = TIM2.cnt().read();
        let now = Instant::now();
        let after = TIM2.cnt().read();
        REPORT.reads.fetch_add(1, Relaxed);
        REPORT.steps_back.fetch_add((now.as_ticks() < last).into(), Relaxed);
        last = now.as_ticks();
        let micros = now.as_micros() as u32;
        REPORT.furthest.fetch_max(before.saturating_sub(micros).max(micros.saturating_sub(after)), Relaxed);
        REPORT.seconds.store(now.as_secs() as u32, Relaxed);

        // Nobody reads the clock then, and only its own alarms keep it from missing a round.
        let is_quiet = quiet_until(now).is_some();
        TIM17.cr1().modify(|w| w.set_cen(!is_quiet));
        if is_quiet {
            asm::wfi();
        }
    }
}

/// TIM2 counts microseconds, and TIM17 asks for an interrupt again and again, to see how long it has to wait.
fn start_the_judges() {
    rcc::enable_and_reset::<peripherals::TIM2>();
    TIM2.psc().write_value(63);
    TIM2.arr().write_value(u32::MAX);
    TIM2.egr().write(|w| w.set_ug(true));

    rcc::enable_and_reset::<peripherals::TIM17>();
    // In no step with the crystal, so that it comes at every point of what the clock does.
    TIM17.arr().write(|w| w.set_arr(5002));
    TIM17.dier().write(|w| w.set_uie(true));
    // SAFETY: its handler is below, and shares only atomics.
    unsafe { interrupt::TIM1_TRG_COM_TIM17.enable() };
}

#[interrupt]
fn TIM1_TRG_COM_TIM17() {
    // It started from 0 again when it asked.
    let waited = TIM17.cnt().read().cnt();
    TIM17.sr().write(|w| w.set_uif(false));
    REPORT.longest_wait.fetch_max(waited.into(), Relaxed);
}

/// The last 5 of every 16 seconds have only the alarms of [`around`].
fn quiet_until(now: Instant) -> Option<Instant> {
    let part = now.as_secs() / 16;
    (now.as_secs() % 16 >= 11).then(|| Instant::from_secs((part + 1) * 16))
}

#[embassy_executor::task]
async fn at_random() {
    let mut random = 0x1234_5678u32;
    loop {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        let now = Instant::now();
        let at = quiet_until(now).unwrap_or(now + Duration::from_ticks(u64::from(random % 400 + 1)));
        Timer::at(at).await;
        judge(at, &REPORT.alarms, &REPORT.latest);
    }
}

/// An alarm, and one that comes before it, set while the timer still takes the first.
#[embassy_executor::task]
async fn overtaking() {
    for lead in (1..=40).cycle() {
        let now = Instant::now();
        let at = quiet_until(now).unwrap_or(now + Duration::from_ticks(lead));
        select(Timer::at(at + Duration::from_ticks(lead)), Timer::at(at)).await;
        judge(at, &REPORT.alarms, &REPORT.latest);
    }
}

#[embassy_executor::task]
async fn around() {
    for ticks in (0xfffe..=0x1_0001).cycle() {
        let rounds = Instant::now().as_ticks() >> 16;
        let at = Instant::from_ticks((rounds << 16) + ticks);
        Timer::at(at).await;
        judge(at, &REPORT.round_alarms, &REPORT.round_latest);
        // Out of the end of this round.
        Timer::after_ticks(TICK_HZ / 10).await;
    }
}

fn judge(at: Instant, count: &AtomicU32, latest: &AtomicU32) {
    let now = Instant::now();
    count.fetch_add(1, Relaxed);
    match now.checked_duration_since(at) {
        Some(late) => _ = latest.fetch_max(late.as_ticks() as u32, Relaxed),
        None => _ = REPORT.early.fetch_add(1, Relaxed),
    }
}
