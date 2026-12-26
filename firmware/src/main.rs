// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;

use cortex_m::peripheral::SCB;
use embassy_executor::{InterruptExecutor, SendSpawner};
use embassy_stm32::{interrupt, interrupt::InterruptExt};

mod bench;
#[expect(dead_code, reason = "no screen and no setting for it yet")]
mod bluetooth;
mod board;
mod bus;
mod calendar;
mod card;
mod clock;
mod crash;
mod display;
mod feedback;
#[expect(dead_code, reason = "nobody writes it yet")]
mod flash;
mod gauge;
mod header;
mod held;
mod interface;
mod interrupts;
mod keys;
mod light;
mod log;
#[expect(dead_code, reason = "the shell does not apply the settings yet")]
mod platform;
#[expect(dead_code, reason = "no job has them yet")]
mod ports;
mod power;
mod radios;
#[expect(dead_code, reason = "nobody keeps the pairings yet")]
mod random;
mod restart;
#[expect(dead_code, reason = "nobody writes the flash or keeps the pairings yet")]
mod second_core;
#[expect(dead_code, reason = "nobody opens a file with these keys yet")]
mod secrets;
mod semaphore;
mod shared;
mod signals;
mod sleep;
mod speaker;
mod strip;
mod time;
mod trial;
mod turns;
#[expect(dead_code, reason = "no command line, script, security key or disk yet")]
mod usb;
mod voice;
mod watch;

use board::Board;
use header::{modules, serial::Which};
use oxiflipper_header::Line;
use oxiflipper_services::{glow::Comfort, kept::LogPort, log::Level};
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
    let (mut core, tasks, wires) = start();
    // The shell is large, and the first thing that this does is to make it. By now the stack is empty again.
    tasks.spawn(defmt::unwrap!(interface::run(wires)));
    loop {
        sleep::rest(&mut core);
    }
}

/// Gives every driver its part. It takes several kilobytes of the stack, and what `main` takes is never free again.
#[inline(never)]
fn start() -> (SCB, SendSpawner, interface::Wires) {
    let mut board = Board::take();
    radios::rest(&mut *defmt::unwrap!(board.shared.bench.try_take()));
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
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    let card: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    tasks.spawn(defmt::unwrap!(card::run(card)));
    for port in Which::ALL {
        tasks.spawn(defmt::unwrap!(modules::run(port, shared)));
    }
    tasks.spawn(defmt::unwrap!(bluetooth::run(board.mailbox, &shared.second_core, &shared.random, &shared.bluetooth)));
    let panel = board.identity.panel;
    let wires = interface::Wires { display: board.display, panel, bus: &shared.display_and_card, keys: board.keys };
    (board.services.core, tasks, wires)
}

/// What the person chose in either firmware, as far as it is kept with the date.
fn take_settings() {
    let system = calendar::system();
    log::take_up_to(system.log_level());
    let port = match system.log_port() {
        LogPort::None => None,
        LogPort::Serial(speed) => Some((Which::Usart, Line::at(speed))),
        LogPort::LowPowerSerial(speed) => Some((Which::Lpuart, Line::at(speed))),
    };
    if let Err(why) = modules::log_to(port) {
        log::say!(Level::Error, "start", "the log cannot go out: {why:?}");
    }
    sleep::only_lightly(system.sleeps_lightly());
    if system.is_silent() {
        light::set_comfort(Comfort { volume: 0, vibrates: false, ..Comfort::default() });
    }
}
