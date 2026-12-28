// SPDX-License-Identifier: GPL-3.0-only

//! From the first instruction to the tasks. Each part of the device gets its one owner here, and each owner its task.

use cortex_m::peripheral::SCB;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals};
use oxiflipper_choices::Choices;
use oxiflipper_header::Line;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{KeyDesk, Pool};
use oxiflipper_services::{kept::LogPort, log::Level};

use crate::{
    arena::Arena,
    beside::{beside, beyond},
    bluetooth,
    board::{self, Board},
    cage::{self, Seat},
    calendar, card, crash, display, feedback,
    header::{modules, serial::Which},
    interface::{self, Around},
    interrupts, keys, light, log,
    platform::{self, beacon::Finder, cable::Users, chosen::Keepers, jobs, presence, roles::Roles},
    ports::{
        self,
        given::{Absent, Given},
        links::Everybody,
        store::Store,
    },
    power, radios,
    shared::Shared,
    sleep, watch,
};

/// Every task runs in the interrupt of a peripheral that the Flipper does not have. What is below it, where `main` ends
/// up, is for an app: one that never waits cannot keep the device from answering a key.
static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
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
pub fn start() -> SCB {
    let (parts, core) = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
    core
}

/// The parts of the chip go over the stack here, which takes several kilobytes. So no task may run before this ends.
#[inline(never)]
fn take_apart() -> (Parts, SCB) {
    let Board { shared, identity, display, keys, card, mailbox, services, mut memory_protection, .. } = Board::take();
    // A radio does not hear of a reset, so one that was sending when the firmware failed is stopped before all else.
    radios::rest(&mut *defmt::unwrap!(shared.bench.try_take()));
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    crash::look_back();
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    obey_the_other_firmware();
    let shared = defmt::unwrap!(cortex_m::singleton!(: Shared = shared));
    (Parts { shared, identity, display, keys, card, mailbox, watchdog: services.watchdog, seat }, core)
}

/// The first task, which starts the others. They run once it is done. What only tasks share is made here: they take turns
/// in one interrupt, so it does not have to be `Sync`.
#[embassy_executor::task(name = "start")]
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
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    let Outside { cable, arena } = outside();
    let keeper = card_keeper(card, shared, arena);
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    for port in Which::ALL {
        tasks.spawn(defmt::unwrap!(modules::run(port, shared)));
    }
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));

    // And one for each owner of what the drivers are for.
    tasks.spawn(defmt::unwrap!(platform::cable::run(cable, &shared.cable, arena, &Absent)));
    tasks.spawn(defmt::unwrap!(platform::plug::run(cable)));
    let Owners { store, pool, cipher, foreman } = owners(shared, arena);
    tasks.spawn(defmt::unwrap!(ports::store::run(store)));
    tasks.spawn(defmt::unwrap!(platform::ending::run(store, keeper, shared)));
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    tasks.spawn(defmt::unwrap!(ports::cipher::run(cipher, &shared.secrets, &shared.second_core)));
    let desks = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    let roles = presence::roles(shared, &identity, arena);
    let (finder, links) = air(roles, store, arena);
    presence::start(tasks, shared, roles, store, desks.pairings, &ports::clock::Ticking);
    let country = platform::region::start(identity.region);
    let choices = choices(store, arena);
    platform::settings::start(tasks, keeper, desks.settings, choices, country);
    let given = Given {
        shared,
        clock: &ports::clock::Ticking,
        battery: &ports::battery::Kept,
        log: &ports::log::Kept,
        store,
        random: pool,
        cipher,
        card: desks.front,
        links,
        cable,
        roles,
        finder,
    };
    tasks.spawn(defmt::unwrap!(jobs::front(foreman, store, given)));
    let wires = interface::Wires { display, panel: identity.panel, bus: &shared.display_and_card, keys };
    let settings = Keepers { store, choices, country };
    let around = Around { foreman, settings, keeper, roles, arena };
    tasks.spawn(defmt::unwrap!(interface::run(wires, around)));
}

struct Outside {
    cable: &'static Users,
    arena: &'static Arena,
}

/// Who has the cable, and the memory for what it is there.
#[inline(never)]
fn outside() -> Outside {
    let cable = defmt::unwrap!(cortex_m::singleton!(: Users = Users::new()));
    // Until there is a command line, a computer sees something only when a job asked for that.
    cable.close(true);
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    Outside { cable, arena }
}

struct Owners {
    store: &'static Store,
    pool: &'static Pool,
    cipher: &'static KeyDesk,
    foreman: &'static jobs::Foreman,
}

/// Apart from the first task, which would need the room for a second one of each on the stack, also under what it calls.
#[inline(never)]
fn owners(shared: &'static Shared, arena: &'static Arena) -> Owners {
    Owners {
        store: defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core)),
        pool: defmt::unwrap!(beyond!(Pool, arena)).write(Pool::new()),
        cipher: defmt::unwrap!(beyond!(KeyDesk, arena)).write(KeyDesk::new()),
        foreman: defmt::unwrap!(beyond!(jobs::Foreman, arena)).write(jobs::Foreman::new()),
    }
}

/// As the owners.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

/// As the owners.
#[inline(never)]
fn choices(store: &'static Store, arena: &'static Arena) -> &'static Choices {
    defmt::unwrap!(beside!(Choices, arena)).write(Choices::new(store))
}

/// What goes on by itself in the second core's radio, and who is there. The beacon that the person left on goes out from
/// here on, without a card.
#[inline(never)]
fn air(
    roles: &'static Roles,
    store: &'static Store,
    arena: &'static Arena,
) -> (&'static Finder<'static>, &'static Everybody<'static>) {
    let finder = defmt::unwrap!(beyond!(Finder<'static>, arena)).write(Finder::new(roles, store));
    let links = defmt::unwrap!(beyond!(Everybody<'static>, arena)).write(Everybody::new(roles, &Absent));
    (finder, links)
}

/// What the person chose in either firmware, as far as it is kept with the date and has no setting here.
fn obey_the_other_firmware() {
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
}
