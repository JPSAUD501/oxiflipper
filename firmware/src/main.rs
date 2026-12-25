// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;
use panic_probe as _;

use cortex_m::asm;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};

mod bench;
#[expect(dead_code, reason = "no screen and no setting for it yet")]
mod bluetooth;
mod board;
mod bus;
mod card;
mod clock;
mod display;
mod feedback;
#[expect(dead_code, reason = "nobody writes it yet")]
mod flash;
mod gauge;
mod header;
mod interface;
mod interrupts;
mod keys;
mod light;
mod power;
#[expect(dead_code, reason = "nobody keeps the pairings yet")]
mod random;
#[expect(dead_code, reason = "nobody writes the flash or keeps the pairings yet")]
mod second_core;
#[expect(dead_code, reason = "nobody opens a file with these keys yet")]
mod secrets;
mod semaphore;
mod shared;
mod speaker;
mod time;
mod trial;
mod turns;

use board::Board;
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
    let board = Board::take();
    defmt::info!("board {}, name {}", board.identity.board, board.identity.name());
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));

    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    // One line for each driver, with what is only its own and what it takes turns with.
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(board.motor, &shared.speaker)));
    let card: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    tasks.spawn(defmt::unwrap!(card::run(card)));
    tasks.spawn(defmt::unwrap!(header::five_volts::run(&shared.bus)));
    for port in header::serial::Which::ALL {
        tasks.spawn(defmt::unwrap!(header::modules::run(port, shared)));
    }
    tasks.spawn(defmt::unwrap!(bluetooth::run(board.mailbox, &shared.second_core, &shared.random, &shared.bluetooth)));
    let panel = board.identity.panel;
    tasks.spawn(defmt::unwrap!(interface::run(board.display, panel, &shared.display_and_card, board.keys)));
    // The services will sleep here instead: see docs/architecture/hardware.md.
    loop {
        asm::wfi();
    }
}
