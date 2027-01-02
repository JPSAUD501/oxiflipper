// SPDX-License-Identifier: GPL-3.0-only

//! The lock on trial: the shell of the firmware with everything that keeps and deletes for it, and with fingers that press
//! what a person would. The display is not on. scripts/lock-test/run.py runs it in the emulator, takes the battery out on
//! the way, damages what is kept, and says if it held.
//!
//! It deletes everything on the device and on its card. It must not run on a device that somebody uses.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    alloc::Layout,
    future::pending,
    mem::{self, MaybeUninit},
    ptr::addr_of_mut,
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::select;
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::Key;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ui::{Code, LockRecord, Settings, Shell};
use oxiflipper_whole::{self as whole, End, Kind, Next};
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
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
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
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod condition;
    pub mod ending;
    pub mod lock;
}
#[path = "../src/ports"]
mod ports {
    pub mod built;
    pub mod clock;
    pub mod files;
    pub mod machine;
    pub mod store;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/rooms.rs"]
mod rooms;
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
#[path = "../src/slips.rs"]
mod slips;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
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

mod made {
    #![allow(dead_code, reason = "nothing here opens a part")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use arena::Arena;
use board::Board;
use platform::{
    ending,
    lock::{self, Lock},
};
use ports::{
    machine::{self, Machine},
    store::{self, Store, Unusable},
};
use rooms::{Rooms, Shelves};
use shared::Shared;

/// What run.py finds in the memory, by its mark. The order is the one there. It stays there over a restart, and a battery
/// that comes out takes it away.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How often this started.
    starts: u32,
    /// What it found of the lock: nothing, a record, one that is lost, or one of another firmware.
    found: u32,
    /// The fingers are done.
    is_ready: u32,
    /// The wrong passcodes in a row that the screen has told of, and those that the shell knows of.
    told: u32,
    wrong: u32,
    is_locked: u32,
    is_erasing: u32,
    /// The longest time from the last key of a passcode to its answer, in microseconds.
    longest: u32,
    screen: [u8; 32],
}

const MARK: [u8; 16] = *b"oxi lock test 01";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

impl Report {
    /// It is for one caller.
    #[inline(never)]
    fn open() -> &'static mut Self {
        // SAFETY: nothing else has it, this runs once in each start, and any bits are a report.
        let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
        let starts = if report.mark == MARK { report.starts + 1 } else { 1 };
        *report = Self {
            mark: MARK,
            starts,
            found: 0,
            is_ready: 0,
            told: 0,
            wrong: 0,
            is_locked: 0,
            is_erasing: 0,
            longest: 0,
            screen: [0; 32],
        };
        report
    }
}

/// What the fingers do. run.py puts it where a theme would be, because a battery that comes out leaves nothing else.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Wakes the lock, if there is one.
    Looks,
    /// Chooses a passcode, and locks.
    Sets,
    /// Gives a wrong one, and nothing can be written.
    GivesUnwritten,
    /// Gives a wrong one, and the shell never hears that it is written.
    GivesUntold,
    /// Gives a wrong one.
    Gives,
    /// Gives one after the other.
    GivesAll,
    Opens,
    /// Gives wrong ones until there are 13, and nobody chose that ten delete everything.
    GivesThirteen,
    /// Gives wrong ones until everything is deleted, because the person chose that.
    GivesTen,
    /// Tries every way to open one that cannot be read.
    TriesAll,
    /// Deletes everything from the lock.
    Deletes,
    /// Reads that everything is deleted.
    Reads,
    /// Takes all settings back, from a device that is open or not.
    Resets,
}

impl Step {
    fn read() -> Self {
        unsafe extern "C" {
            // memory.x says where it is.
            static _theme_start: u32;
        }
        // SAFETY: the flash is always there to read, and nothing here writes this page.
        match unsafe { (&raw const _theme_start).read_volatile() } {
            1 => Self::Sets,
            2 => Self::GivesUnwritten,
            3 => Self::GivesUntold,
            4 => Self::Gives,
            5 => Self::GivesAll,
            6 => Self::Opens,
            7 => Self::GivesThirteen,
            8 => Self::GivesTen,
            9 => Self::TriesAll,
            10 => Self::Deletes,
            11 => Self::Reads,
            12 => Self::Resets,
            _ => Self::Looks,
        }
    }
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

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
    card: board::Card,
    identity: Identity,
    mailbox: Peri<'static, IPCC>,
}

struct Place {
    arena: &'static Arena,
    shell: &'static mut Shell<System<Rooms>>,
}

// SAFETY: `start` does not use it anymore when the first task gets it, and all tasks take turns in one interrupt.
unsafe impl Send for Place {}

/// No task runs before the others here have ended, because each takes several kilobytes of the stack.
#[inline(never)]
fn start() {
    let parts = take_apart();
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    let place = take_place(arena);
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts, place)));
}

#[inline(never)]
fn take_apart() -> Parts {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    Parts { shared, card: board.card, identity: board.identity, mailbox: board.mailbox }
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts, place: Place) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, identity, mailbox } = parts;
    let keeper = keeper(card, shared);
    let Place { arena, shell } = place;
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    let machine: &Machine = defmt::unwrap!(
        cortex_m::singleton!(: Machine = Machine::new(identity, store, keeper, shared.bluetooth, arena, shared))
    );
    let lock: &Lock = defmt::unwrap!(cortex_m::singleton!(: Lock = Lock::new(store, machine)));
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    tasks.spawn(defmt::unwrap!(ending::run(store, keeper, shared)));
    tasks.spawn(defmt::unwrap!(lock::run(lock)));
    tasks.spawn(defmt::unwrap!(walk(store, lock, shell)));
}

const PASSCODE: [Key; 4] = [Key::Up, Key::Right, Key::Ok, Key::Left];
/// The device waits so long until it takes the next key for another one, in milliseconds.
const BETWEEN: u32 = 50;
const HELD: u32 = 1_000;

/// Whoever has the device. The clock of the shell goes on as they say, so nobody waits four minutes here.
struct Hand {
    shell: &'static mut Shell<System<Rooms>>,
    store: &'static Store,
    lock: &'static Lock,
    report: &'static mut Report,
    now: u32,
}

impl Hand {
    fn follow(&mut self) {
        if let Some(is_locked) = self.lock.follow(self.shell) {
            self.report.is_locked = is_locked.into();
        }
        let tries = &self.shell.settings.tries;
        self.report.wrong = tries.wrong().into();
        if !tries.is_checking() {
            self.report.told = tries.wrong().into();
        }
        self.report.is_erasing = self.shell.is_erasing().into();
        self.look();
    }

    #[inline(never)]
    fn look(&mut self) {
        let look = self.shell.look(0);
        let mut name = [0; 32];
        name.iter_mut().zip(look.name().bytes()).for_each(|(place, letter)| *place = letter);
        self.report.screen = name;
    }

    fn wait(&mut self, milliseconds: u32) {
        self.now += milliseconds;
        self.shell.tick(self.now);
        self.follow();
    }

    /// As the firmware does with each touch of a key.
    fn press(&mut self, key: Key, milliseconds: u32) {
        self.store.key_pressed();
        self.shell.down(key, self.now);
        self.follow();
        self.wait(milliseconds);
        self.shell.up(key, self.now);
        self.follow();
        self.wait(BETWEEN);
    }

    fn give(&mut self, keys: [Key; 4]) {
        self.wait(self.shell.settings.tries.wait() + 100);
        self.look();
        self.wake();
        keys.into_iter().for_each(|key| self.press(key, BETWEEN));
    }

    /// The lock says what opens it after the first key.
    fn wake(&mut self) {
        if self.report.screen.starts_with(b"lock\0") {
            self.press(Key::Back, BETWEEN);
        }
    }

    async fn give_wrong(&mut self) {
        self.give([Key::Down; 4]);
        self.answered().await;
    }

    async fn answered(&mut self) {
        let start = Instant::now();
        while self.shell.settings.tries.is_checking() {
            self.lock.has_news().await;
            self.follow();
        }
        self.report.longest = self.report.longest.max(start.elapsed().as_micros() as u32);
    }

    async fn all_written(&self) {
        defmt::assert!(self.store.all_written(Duration::from_secs(30)).await);
    }

    /// Nobody is at the keys, and what is on the screen stays there. Only the deleting goes on.
    async fn live(&mut self) -> ! {
        self.report.is_ready = 1;
        loop {
            select(self.lock.has_news(), Timer::after_millis(20)).await;
            self.wait(if self.shell.is_erasing() { 20 } else { 0 });
        }
    }
}

/// The shell is in the arena, because the stack needs the room beside all that is always there.
#[inline(never)]
fn take_place(arena: &'static Arena) -> Place {
    let block = defmt::unwrap!(arena.block(Layout::new::<Shell<System<Rooms>>>()));
    let mut place = block.start().cast();
    mem::forget(block);
    // SAFETY: the block has room for a shell and lies as one has to. It is never given back, so nobody else gets it.
    let place = unsafe { place.as_mut() };
    Place {
        arena,
        shell: Shell::new_in(place, || System::new(Rooms(Shelves::start(arena, &made::MANIFEST))), Settings::default()),
    }
}

#[embassy_executor::task]
async fn walk(store: &'static Store, lock: &'static Lock, shell: &'static mut Shell<System<Rooms>>) {
    let report = Report::open();
    let now = 0;
    report.found = match store.find_lock(&mut [0; LockRecord::SIZE]) {
        Ok(None) => 0,
        Ok(Some(_)) => 1,
        Err(Unusable::Lost) => 2,
        Err(Unusable::Foreign) => 3,
    };
    // After it deleted everything there is nothing left to do.
    let step = if report.starts > 1 { Step::Looks } else { Step::read() };
    shell.settings.lock.erase_after_ten = step == Step::GivesTen;
    // Else it is always locked now, and nobody sees what was kept.
    shell.settings.lock.at_start = false;
    _ = lock.bring_back(shell, now);
    shell.start_up(now);
    let mut hand = Hand { shell, store, lock, report, now };
    hand.follow();
    if step == Step::TriesAll {
        // Up was down as it started, and OK says yes to that.
        hand.shell.ask_to_forget(hand.now);
        hand.press(Key::Ok, BETWEEN);
    }
    // Until the picture of the start is over.
    hand.wait(5_000);
    match step {
        Step::Looks => {
            hand.wake();
            hand.all_written().await;
        }
        Step::Sets => {
            hand.shell.settings.code = Code::new(&PASSCODE);
            hand.shell.lock();
            hand.wait(1_000);
            hand.all_written().await;
        }
        Step::GivesUnwritten => {
            let _still = store.hold_still();
            hand.give([Key::Down; 4]);
            Timer::after_millis(500).await;
            hand.wait(BETWEEN);
            // Nor does the right one tell it.
            PASSCODE.into_iter().for_each(|key| hand.press(key, BETWEEN));
            hand.report.is_ready = 1;
            pending::<()>().await;
        }
        Step::GivesUntold => {
            hand.give([Key::Down; 4]);
            hand.all_written().await;
            hand.report.is_ready = 1;
            pending::<()>().await;
        }
        Step::Gives => hand.give_wrong().await,
        Step::GivesAll => loop {
            hand.report.is_ready = 1;
            hand.give_wrong().await;
        },
        Step::Opens => {
            hand.give(PASSCODE);
            hand.all_written().await;
        }
        Step::GivesThirteen => {
            while hand.report.wrong < 13 {
                hand.give_wrong().await;
            }
            hand.all_written().await;
        }
        Step::GivesTen => {
            // The device waits for this one before it erases what is in the flash, so there is time to cut it.
            let _working = ending::begin(Kind::Job);
            while !hand.shell.is_erasing() {
                hand.give_wrong().await;
            }
            hand.live().await;
        }
        Step::TriesAll => {
            hand.press(Key::Back, HELD);
            PASSCODE.into_iter().for_each(|key| hand.press(key, BETWEEN));
            hand.wait(60_000);
            hand.press(Key::Back, BETWEEN);
            hand.press(Key::Ok, BETWEEN);
            hand.all_written().await;
        }
        Step::Reads => {
            hand.press(Key::Ok, BETWEEN);
            hand.all_written().await;
        }
        Step::Resets => ending::ask(End { next: Next::Again, settings: whole::Settings::Erased(None) }),
        Step::Deletes => {
            hand.press(Key::Back, BETWEEN);
            hand.press(Key::Ok, HELD);
        }
    }
    hand.live().await;
}
