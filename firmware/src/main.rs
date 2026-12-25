// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;

use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};

mod bench;
mod board;
mod bus;
mod calendar;
mod clock;
mod crash;
mod display;
mod feedback;
mod gauge;
mod held;
mod interface;
mod interrupts;
mod keys;
mod light;
mod log;
mod power;
mod restart;
mod semaphore;
mod shared;
mod sleep;
mod speaker;
mod strip;
mod time;
mod turns;
mod watch;

use board::Board;
use oxiflipper_services::{glow::Comfort, log::Level};
use shared::Shared;

/// Every task runs in the interrupt of a peripheral that the Flipper does not have. What is below it, where `main` ends
/// up, is for an app: one that never waits cannot keep the device from answering a key.
static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut board = Board::take();
    crash::protect(&mut board.memory_protection);
    crash::look_back();
    calendar::start(board.services.clock, board.services.saved);
    take_settings();
    let identity = &board.identity;
    let (version, name) = (identity.board.unwrap_or_default(), identity.name().unwrap_or_default());
    log::say!(Level::Info, "start", "{name}, board {version}, serial number {}", identity.serial);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));

    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    // One line for each driver, with what is only its own and what it takes turns with.
    watch::start(board.services.watchdog);
    tasks.spawn(defmt::unwrap!(watch::run()));
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(log::run(shared, calendar::system().log_port())));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    let panel = board.identity.panel;
    tasks.spawn(defmt::unwrap!(interface::run(board.display, panel, &shared.display_and_card, board.keys)));
    let mut core = board.services.core;
    loop {
        sleep::rest(&mut core);
    }
}

/// What the person chose in either firmware, as far as it is kept with the date.
fn take_settings() {
    let system = calendar::system();
    log::take_up_to(system.log_level());
    sleep::only_lightly(system.sleeps_lightly());
    if system.is_silent() {
        light::set_comfort(Comfort { volume: 0, vibrates: false, ..Comfort::default() });
    }
}
