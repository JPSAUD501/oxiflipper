// SPDX-License-Identifier: GPL-3.0-only

//! Goes through what a person can choose for three LEDs of any color behind the display. Nothing here can read them back:
//! scripts/colors-test/run.py runs this in the emulator, takes down each edge on their wire, and knows what has to come.
//! Between two parts the motor vibrates, which only happens while the wire is not theirs.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use cortex_m::{
    asm,
    peripheral::{DWT, SYST},
};
use cortex_m_rt::exception;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_ports::Backlight as _;
use oxiflipper_services::{
    colors::{Look, ORANGE, Rainbow, Rgb},
    glow,
};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod comfort;
}
#[path = "../src/ports"]
mod ports {
    pub mod backlight;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use board::Board;
use feedback::Touch;
use platform::comfort::{Comfort, apply};
use report::Findings;
use shared::Shared;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// For how long the interrupt below keeps everybody waiting, in cycles.
static BUSY: AtomicU32 = AtomicU32::new(0);

/// Comes before the tasks, as those of a radio do.
#[exception]
fn SysTick() {
    let start = DWT::cycle_count();
    while DWT::cycle_count().wrapping_sub(start) < BUSY.load(Relaxed) {}
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(try_all()));
    loop {
        asm::wfi();
    }
}

/// Every so many cycles the interrupt above comes, and keeps the others waiting for `busy` of them. Never with 0.
fn disturb(every: u32, busy: u32) {
    BUSY.store(busy, Relaxed);
    // SAFETY: nothing else has this timer of the core. The firmware does not use it.
    unsafe {
        let timer = &*SYST::PTR;
        timer.csr.write(0);
        timer.rvr.write(every.saturating_sub(1));
        timer.cvr.write(0);
        if every != 0 {
            /// It counts cycles of the core, asks for its interrupt, and runs.
            const ON: u32 = 0b111;
            timer.csr.write(ON);
        }
    }
}

/// The script tells two parts from each other by this.
async fn rest() {
    Timer::after_millis(1200).await;
}

fn choose(colors: Option<Look>) {
    choose_at(100, colors);
}

/// Each key is felt for 20 ms, where the motor is one.
fn choose_at(display: u8, colors: Option<Look>) {
    let keys = Touch { milliseconds: 20, when_pressed: true, when_let_go: false };
    let likes = glow::Comfort { display, ..glow::Comfort::MOST };
    apply(&Comfort { likes, keys, colors, ..Comfort::default() });
}

fn light_display(is_display_lit: bool) {
    light::wish(light::Wish { is_display_lit, ..light::Wish::default() });
}

#[embassy_executor::task]
async fn try_all() {
    let mut found = Findings;
    let still = Look::Still([ORANGE, [0, 0, 255].into(), [255, 255, 255].into()]);
    let none = Look::Still([Rgb::default(); 3]);
    let wave = Rainbow { is_wave: true, step: 5, every: 100, strength: 255 };

    // A Flipper as it is made: its display goes on and off, and the only thing on the pin is a key that is felt.
    choose(None);
    for is_lit in [true, false, true] {
        light_display(is_lit);
        rest().await;
    }
    feedback::key(true);
    rest().await;

    choose(Some(still));
    rest().await;
    feedback::key(true);
    feedback::ring();
    rest().await;
    light_display(false);
    rest().await;
    light_display(true);
    rest().await;
    choose_at(50, Some(still));
    rest().await;
    let backlight = ports::backlight::Backlight::new();
    backlight.show([[255, 0, 0]; 3]);
    Timer::after_millis(100).await;
    drop(backlight);
    rest().await;
    choose(Some(still));
    rest().await;

    let slow = Rainbow { is_wave: false, step: 25, every: 250, strength: 128 };
    for rainbow in [wave, Rainbow { step: -5, ..wave }, slow] {
        choose(Some(Look::Moves(rainbow)));
        Timer::after_millis(1050).await;
        choose(Some(none));
        rest().await;
    }
    choose(Some(Look::Moves(wave)));
    Timer::after_millis(250).await;
    light_display(false);
    rest().await;
    light_display(true);
    Timer::after_millis(350).await;
    choose(Some(still));
    rest().await;

    // The person has them no longer. Until they are off, the wire is not the motor's.
    choose(None);
    feedback::key(true);
    rest().await;
    feedback::key(true);
    rest().await;

    const MICROSECOND: u32 = 64;
    disturb(37 * MICROSECOND, 5 * MICROSECOND);
    choose(Some(still));
    rest().await;
    disturb(300 * MICROSECOND, 30 * MICROSECOND);
    light_display(false);
    rest().await;
    light_display(true);
    rest().await;
    disturb(0, 0);

    let start = Instant::now();
    light::turn_off();
    let is_out = with_timeout(Duration::from_secs(1), light::went_out()).await.is_ok();
    // `power.rs` waits for so long before it cuts the battery off.
    found.is("all is dark before the battery is cut off", is_out && start.elapsed() < Duration::from_millis(150));
    rest().await;
    found.end();
}
