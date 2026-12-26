// SPDX-License-Identifier: GPL-3.0-only

//! The cable with a computer at its other end that types commands and speaks the old messages, for
//! scripts/console-test/run.py, which is that computer in the emulator. The firmware does not start this yet, so there is
//! an interface here that is as small as can be: a square for each key, dark while it is down, and OK and Back for what
//! the person is asked. While a finger holds Up, a job has the card.
//!
//! A computer can write to the card and delete from it, once OK is pressed.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::select3;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Area, Canvas, Frame, Ink, Key, Moment, Turn};
use oxiflipper_device::Move;
use oxiflipper_link::MOST_PAIRINGS;
use oxiflipper_parts::{
    identity::{Identity, Panel},
    keys::Contacts,
};
use oxiflipper_services::log::Level;
use panic_probe as _;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod bluetooth;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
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
#[allow(dead_code, reason = "it has no job here")]
mod flash;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform/mod.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod platform;
#[path = "../src/ports/mod.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod ports;
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/radios/mod.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod radios;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/signals/mod.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod signals;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/voice.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod voice;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::Arena;
use board::Board;
use platform::{
    cable::{self, Role, Users},
    console::{Console, Memory, Question},
};
use ports::device::{Files, Own};
use shared::Shared;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many bytes the console has, with all of its buffers.
    size: AtomicU32,
    /// 0 for none, 1 for a command and 2 for a program.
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
    Parts { shared, identity, keeper, display: board.display, keys: board.keys }
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, identity, keeper, display, keys } = parts;
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let users: &Users = defmt::unwrap!(cortex_m::singleton!(: Users = Users::new()));
    let console = console(shared, identity, keeper, arena, users);
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(screen(display, identity.panel, shared, keys, console)));
    tasks.spawn(defmt::unwrap!(hold_the_card(keeper)));
    let usual: &dyn Role = console;
    tasks.spawn(defmt::unwrap!(cable::run(users, &shared.cable, arena, usual)));
    tasks.spawn(defmt::unwrap!(serve(console)));
}

/// Apart from the first task, which would keep the room for all of it.
#[inline(never)]
fn console(
    shared: &'static Shared,
    identity: &'static Identity,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
    users: &'static Users,
) -> &'static Console {
    let own: &Own = defmt::unwrap!(cortex_m::singleton!(: Own = Own::new(shared, identity, arena)));
    let files: &Files = defmt::unwrap!(cortex_m::singleton!(: Files = Files::new(keeper, identity)));
    let memory = defmt::unwrap!(cortex_m::singleton!(: Memory = Memory::new()));
    let parts = platform::console::Parts { own, files, random: &shared.random, users, name: identity.name() };
    let console = Console::new(memory, parts, [None; MOST_PAIRINGS], 1);
    defmt::unwrap!(cortex_m::singleton!(: Console = console))
}

#[embassy_executor::task]
async fn serve(console: &'static Console) {
    console.run().await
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
                Key::Ok if is_down => console.answer(true),
                Key::Back if is_down && question.is_some() => console.answer(false),
                Key::Back if is_down && acting.is_some_and(|acting| acting.is_for_back) => console.stop(),
                _ => {}
            }
        }
    }
}
