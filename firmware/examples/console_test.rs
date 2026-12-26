// SPDX-License-Identifier: GPL-3.0-only

//! The cable with a computer at its other end that types commands and speaks the old messages, for
//! scripts/console-test/run.py, which is that computer in the emulator. The firmware does not start this yet, so there is
//! an interface here that is as small as can be: a square for each key, dark while it is down, and OK and Back for what
//! the person is asked. While a finger holds Up, a job has the card.
//!
//! A computer can write to the card and delete from it, once OK is pressed, and with `bt` it can have the radio of the second
//! core send. A package is only installed after another OK. In the emulator there is no air, and on a device there is.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::select3;
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_bluetooth::{Address, Name, information};
use oxiflipper_design::{Area, Canvas, Frame, Ink, Key, Moment, Turn};
use oxiflipper_device::Move;
use oxiflipper_link::MOST_PAIRINGS;
use oxiflipper_parts::{
    identity::{Identity, Panel},
    keys::Contacts,
};
use oxiflipper_ports::{Desk, Permit};
use oxiflipper_second_core::{About, Me, Shelf};
use oxiflipper_services::log::Level;
use oxiflipper_storage::Stamp;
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
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
    pub mod card;
    pub mod condition;
    pub mod console;
    pub mod ending;
    pub mod factory_keys;
    pub mod plug;
    pub mod roles;
}
#[path = "../src/ports"]
mod ports {
    pub mod battery;
    pub mod built;
    pub mod cipher;
    pub mod clock;
    pub mod device;
    pub mod files;
    pub mod machine;
    pub mod store;
    pub mod tester;
    pub mod unpacking;
    pub mod update;
    pub mod updating;
    pub mod vault;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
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
#[path = "../src/signals/mod.rs"]
mod signals;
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
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use board::Board;
use platform::{
    cable::Users,
    console::{Console, Doors, Memory, Question},
    ending,
    roles::Roles,
};
use ports::{
    device::{Files, Own},
    files::Desks,
    machine::{self, Machine},
    store::{self, Store},
    tester::Tester,
    update::Updates,
    updating::{self, Updating},
    vault::Vault,
};
use shared::Shared;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many bytes the console has, with all of its buffers.
    size: AtomicU32,
    /// 0 for none, 1 for a command, 2 for a program and 3 for a package.
    question: AtomicU32,
    /// 0 for nobody, 1 for one that Back does not stop and 2 for one that it does.
    acting: AtomicU32,
    /// Keys that went down.
    presses: AtomicU32,
    /// A job has the card.
    has_card: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi console tes1",
    size: AtomicU32::new((size_of::<Memory>() + size_of::<Console>()) as u32),
    question: AtomicU32::new(0),
    acting: AtomicU32::new(0),
    presses: AtomicU32::new(0),
    has_card: AtomicU32::new(0),
};

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
/// A finger went onto Up, or left it.
static HOLDS: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    identity: &'static Identity,
    keeper: &'static card::Keeper,
    display: display::Wires,
    keys: keys::Wires,
    mailbox: Peri<'static, IPCC>,
}

/// What `main` has on the stack is never free again, so it has nothing.
#[inline(never)]
fn start() {
    let parts = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// The parts of the chip go over the stack here, as in the firmware, and no task may run before this ends.
#[inline(never)]
fn take_apart() -> Parts {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    log::take_up_to(calendar::system().log_level());
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let identity: &Identity = defmt::unwrap!(cortex_m::singleton!(: Identity = board.identity));
    let keeper: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    Parts { shared, identity, keeper, display: board.display, keys: board.keys, mailbox: board.mailbox }
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, identity, keeper, display, keys, mailbox } = parts;
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    let users: &Users = defmt::unwrap!(cortex_m::singleton!(: Users = Users::new()));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let machine: &Machine = defmt::unwrap!(cortex_m::singleton!(
        : Machine = Machine::new(*identity, store, keeper, shared.bluetooth, arena)
    ));
    let updating: &Updating =
        defmt::unwrap!(cortex_m::singleton!(: Updating = Updating::new(Updates::new(machine, arena), arena)));
    let roles: &Roles =
        defmt::unwrap!(cortex_m::singleton!(: Roles = Roles::new(shared.bluetooth, &shared.random, about(), me())));
    let console = console(shared, identity, keeper, arena, roles, updating);
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(screen(display, identity.panel, shared, keys, console)));
    tasks.spawn(defmt::unwrap!(hold_the_card(keeper)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(ending::run(store, keeper, shared)));
    tasks.spawn(defmt::unwrap!(platform::plug::run(users)));
    tasks.spawn(defmt::unwrap!(platform::cable::run(users, &shared.cable, arena, console)));
    tasks.spawn(defmt::unwrap!(serve(console)));
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));
    tasks.spawn(defmt::unwrap!(own(roles, store)));
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    let Desks { asked, .. } = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    tasks.spawn(defmt::unwrap!(updating::run(updating, asked)));
}

/// Apart from the first task, which would keep the room for all of it.
#[inline(never)]
fn console(
    shared: &'static Shared,
    identity: &'static Identity,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
    roles: &'static Roles,
    updating: &'static Updating,
) -> &'static Console {
    let own: &Own = defmt::unwrap!(cortex_m::singleton!(: Own = Own::new(shared, identity, arena)));
    let files: &Files = defmt::unwrap!(cortex_m::singleton!(: Files = Files::new(keeper, identity, arena)));
    let memory = defmt::unwrap!(cortex_m::singleton!(: Memory = Memory::new()));
    let vault = Vault::new(&shared.secrets, &shared.second_core);
    let doors = Doors { own, files, tester: Tester::new(roles), vault, updating };
    let console = Console::new(memory, doors, &shared.random, [None; MOST_PAIRINGS], 1);
    defmt::unwrap!(cortex_m::singleton!(: Console = console))
}

#[embassy_executor::task]
async fn own(roles: &'static Roles, store: &'static Store) {
    // Nobody says that there is a card, so nothing is asked here.
    let desk = Desk::new();
    let giver = defmt::unwrap!(roles.bluetooth().giver());
    // Without a test the phones find the device.
    roles.set_phones(true);
    roles.run(giver, Shelf::new(store, &desk), || Stamp::EARLIEST).await
}

fn me() -> Me {
    Me { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None }
}

fn about() -> About {
    About {
        software: information::software_revision("0123abcd", "console-test", "1", "25-12-2026"),
        protocol: Name::new("0.25"),
    }
}

/// OK was pressed for the package.
struct Pressed;
impl Permit for Pressed {}

#[embassy_executor::task]
async fn serve(console: &'static Console) {
    console.run().await;
}

#[embassy_executor::task]
async fn hold_the_card(keeper: &'static card::Keeper) {
    loop {
        if HOLDS.wait().await {
            let files = keeper.files().await;
            REPORT.has_card.store(1, Relaxed);
            while HOLDS.wait().await {}
            drop(files);
            REPORT.has_card.store(0, Relaxed);
        }
    }
}

#[embassy_executor::task]
async fn screen(
    display: display::Wires,
    panel: Panel,
    shared: &'static Shared,
    keys: keys::Wires,
    console: &'static Console,
) {
    let bus = &shared.display_and_card;
    let mut display = defmt::unwrap!(display::Display::start(display, bus, panel).await);
    let (mut keys, mut contacts) = (keys::Keys::new(keys), Contacts::default());
    let mut down = [false; Key::ALL.len()];
    loop {
        let question = console.question();
        REPORT.question.store(
            match question {
                None => 0,
                Some(Question::Command(_)) => 1,
                Some(Question::Program(_)) => 2,
                Some(Question::Install) => 3,
            },
            Relaxed,
        );
        let acting = console.acting();
        REPORT.acting.store(acting.map_or(0, |acting| 1 + u32::from(acting.is_for_back)), Relaxed);

        let mut frame = Frame::new();
        let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default());
        for (at, is_down) in (0..).zip(down) {
            let square = Area::new(4 + 20 * at, 20, 16, 16);
            if is_down { canvas.fill(square, Ink::Dark) } else { canvas.outline(square) }
        }
        defmt::unwrap!(display.show(bus.take().await, &frame));

        // One change for each picture, so that a program sees every one.
        let touch = loop {
            if let Some((key, is_down)) = contacts.read(keys.closed()) {
                break Some((Move { key, is_down }, true));
            }
            if let Some(touch) = ports::device::next_move() {
                break Some((touch, false));
            }
            if (console.question(), console.acting()) != (question, acting) {
                break None;
            }
            if contacts.is_at_rest() {
                select3(keys.close(), ports::device::moves(), console.changed()).await;
            } else {
                Timer::after_millis(10).await;
            }
        };
        let Some((touch, is_by_finger)) = touch else { continue };
        let Move { key, is_down } = touch;
        ports::device::moved(touch);
        down[key as usize] = is_down;
        if is_down {
            REPORT.presses.fetch_add(1, Relaxed);
            log::say!(Level::Info, "screen", "{key:?} went down");
        }
        if is_by_finger {
            match key {
                Key::Up => HOLDS.signal(is_down),
                Key::Ok if is_down && question == Some(Question::Install) => console.install(&Pressed),
                Key::Ok if is_down => console.answer(true),
                Key::Back if is_down && question.is_some() => console.answer(false),
                Key::Back if is_down && acting.is_some_and(|acting| acting.is_for_back) => console.stop(),
                _ => {}
            }
        }
    }
}
