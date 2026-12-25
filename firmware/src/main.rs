// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;
use panic_probe as _;

use cortex_m::asm;
use embassy_executor::InterruptExecutor;
use embassy_futures::join::join4;
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_sync::signal::Signal;

mod bench;
mod board;
mod bus;
mod clock;
mod display;
mod feedback;
mod gauge;
mod interface;
mod keys;
mod light;
mod power;
mod semaphore;
mod speaker;
mod time;

use board::Board;
use display::Display;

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
    #[cfg(feature = "everything")]
    oxiflipper_everything::all();
    let board = Board::take();
    // Below every driver, so that none waits for a picture to be drawn.
    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(run(board)));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn run(board: Board) {
    let Board { identity, display, card_select: _card_select, keys, bus, motor, speaker, bench: _bench } = board;
    defmt::info!("board {}, name {}", identity.board, identity.name());
    let display = defmt::unwrap!(Display::start(display, identity.panel).await);
    let (wishes, patterns, batteries) = (Signal::new(), Signal::new(), Signal::new());
    join4(
        interface::run(display, keys, &wishes, &patterns, &batteries),
        light::run(&bus, &wishes),
        feedback::run(motor, speaker, &patterns),
        power::run(&bus, &batteries),
    )
    .await;
}
