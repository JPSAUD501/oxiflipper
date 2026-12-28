// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;

use cortex_m::peripheral::SCB;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals};

#[allow(dead_code, reason = "the loader uses the rest of it")]
mod arena;
mod bench;
#[expect(dead_code, reason = "no screen and no setting for it yet")]
mod bluetooth;
mod board;
mod bus;
mod cage;
mod calendar;
mod card;
mod clock;
mod crash;
#[expect(dead_code, reason = "no job runs yet")]
mod curve;
mod display;
mod feedback;
#[expect(dead_code, reason = "nobody writes it yet")]
mod flash;
mod gauge;
mod header;
mod held;
mod interface;
mod interrupts;
mod kept;
mod keys;
mod light;
mod log;
#[expect(dead_code, reason = "no role is on the cable yet")]
mod placed;
mod platform;
#[expect(dead_code, reason = "no job runs yet")]
mod ports;
mod power;
#[expect(dead_code, reason = "no job runs yet")]
mod radios;
#[expect(dead_code, reason = "nobody keeps the pairings yet")]
mod random;
mod restart;
mod rooms;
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
mod urgent;
#[expect(dead_code, reason = "no command line, script, security key or disk yet")]
mod usb;
mod voice;
mod watch;

use board::Board;
use cage::Seat;
use header::{modules, serial::Which};
use oxiflipper_header::Line;
use oxiflipper_parts::identity::Identity;
use oxiflipper_services::{glow::Comfort, kept::LogPort, log::Level};
use platform::cable::Users;
use ports::store::{self, Store};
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
    let mut core = start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

/// What the first task gives to the others.
struct Parts {
    shared: &'static Shared,
    identity: Identity,
    display: display::Wires,
    keys: keys::Wires,
    card: board::Card,
    mailbox: Peri<'static, peripherals::IPCC>,
    watchdog: Peri<'static, peripherals::IWDG>,
    #[expect(dead_code, reason = "no app is opened yet")]
    seat: Seat,
}

/// What has to be right before any task runs. What `main` has on the stack is never free again, so it only gets what it
/// needs until the end.
#[inline(never)]
fn start() -> SCB {
    let (parts, core) = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
    core
}

/// The parts of the chip go over the stack here, which takes several kilobytes. So no task may run before this ends.
#[inline(never)]
fn take_apart() -> (Parts, SCB) {
    let Board { shared, identity, display, keys, card, mailbox, services, mut memory_protection, .. } = Board::take();
    radios::rest(&mut *defmt::unwrap!(shared.bench.try_take()));
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    crash::look_back();
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    take_settings();
    let shared = defmt::unwrap!(cortex_m::singleton!(: Shared = shared));
    (Parts { shared, identity, display, keys, card, mailbox, watchdog: services.watchdog, seat }, core)
}

/// The first task, which starts the others. They run once it is done. What only tasks share is made here: they take turns
/// in one interrupt, so it does not have to be `Sync`.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, identity, display, keys, card, mailbox, watchdog, .. } = parts;
    crash::tell();
    let (version, name) = (identity.board.unwrap_or_default(), identity.name().unwrap_or_default());
    log::say!(Level::Info, "start", "{name}, board {version}, serial number {}", identity.serial);

    // One line for each driver, with what is only its own and what it takes turns with.
    watch::start(watchdog);
    tasks.spawn(defmt::unwrap!(watch::run()));
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    let cable = users_of_the_cable();
    tasks.spawn(defmt::unwrap!(platform::plug::run(cable)));
    tasks.spawn(defmt::unwrap!(platform::command_line::run(cable)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    let keeper = card_keeper(card, shared);
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let store = the_store(shared);
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(platform::ending::run(store, keeper, shared)));
    for port in Which::ALL {
        tasks.spawn(defmt::unwrap!(modules::run(port, shared)));
    }
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));
    let wires = interface::Wires { display, panel: identity.panel, bus: &shared.display_and_card, keys };
    tasks.spawn(defmt::unwrap!(interface::run(wires)));
}

/// Apart from the first task, which would need the room for a second one on the stack, also under what it calls.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// As with the card.
#[inline(never)]
fn the_store(shared: &'static Shared) -> &'static Store {
    defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)))
}

/// As with the card. A device that starts locked shows a computer nothing, so there is no command line until the interface
/// says whether it is.
#[inline(never)]
fn users_of_the_cable() -> &'static Users {
    let users = defmt::unwrap!(cortex_m::singleton!(: Users = Users::new()));
    users.close(true);
    users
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
