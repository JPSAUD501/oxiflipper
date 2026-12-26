// SPDX-License-Identifier: GPL-3.0-only

//! The screens of the firmware with the job that installs updates, saves and puts back settings, and repairs the files, over
//! the port, behind the resident part. It has the areas as the catalog has them, but only those on the way to this one, and
//! nobody does the works of the others. `cargo bundle --example update_test` makes a package of it, and scripts/update-test/run.py puts that on a card
//! with others that must be refused, presses the keys and reads the display in the emulator.
//!
//! With Down held as it starts it is a device that was locked when it was turned off.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    cell::Cell,
    future::Future,
    mem::MaybeUninit,
    ptr::addr_of_mut,
    task::{Context, Poll, Waker},
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_update::{self as update, Asker};
use oxiflipper_card::State;
use oxiflipper_design::Key;
use oxiflipper_parts::{
    identity::Identity,
    keys::{Contacts, KEYS},
};
use oxiflipper_ports::Permit;
use oxiflipper_ui::{BadCard, By, Ending, Order, SdCard, Settings, Shell, Told, Work as _, oxi::ProblemCode};
use panic_probe as _;

mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        update: Update = oxiflipper_area_update::Update;
        settings: Settings = oxiflipper_area_settings::Settings;
    }
}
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
#[path = "../src/interface.rs"]
mod interface;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/jobs/mod.rs"]
mod jobs;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/ports/mod.rs"]
mod ports;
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
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/trial.rs"]
mod trial;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use areas::{Found, System, Work};
use arena::Arena;
use board::Board;
use display::Display;
use jobs::update::Update;
use keys::Keys;
use platform::ending;
use ports::{
    clock::Ticking,
    files::{Desks, OwnDesk},
    machine::{self, Machine},
    store::{self, Store},
    update::Updates,
};
use shared::Shared;
use trial::Trial;

/// In milliseconds.
const LOOKS: u64 = 10;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    which: [u8; 16],
    /// The name of the screen that is on.
    screen: [u8; 32],
    /// How many came until now.
    screens: u32,
    /// The largest future of a job, in bytes, and the most that the jobs had of the arena.
    job: u32,
    arena: u32,
    /// What nobody wrote to of the stack.
    stack_left: u32,
}

const MARK: [u8; 16] = *b"oxi updatetest 2";
/// run.py changes this in the older one of two.
#[used]
static WHICH: [u8; 16] = *b"the newer one...";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

impl Report {
    /// It is for one caller.
    #[inline(never)]
    fn open() -> &'static mut Self {
        // SAFETY: nothing else has it, this runs once in each start, and any bits are a report.
        let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
        // SAFETY: it is a static of this program, and always there to read.
        let which = unsafe { (&raw const WHICH).read_volatile() };
        *report = Self { mark: MARK, which, screen: [0; 32], screens: 0, job: 0, arena: 0, stack_left: 0 };
        report
    }

    fn shows(&mut self, name: &str) {
        let mut screen = [0; 32];
        for (to, from) in screen.iter_mut().zip(name.bytes()) {
            *to = from;
        }
        (self.screen, self.screens) = (screen, self.screens + 1);
        self.stack_left = stack_left();
    }
}

/// The start painted all of it.
fn stack_left() -> u32 {
    unsafe extern "C" {
        // From the linker script of cortex-m-rt.
        static __sheap: u32;
        static _stack_start: u32;
    }
    const PAINT: u32 = 0xcccc_cccc;
    let (start, end) = (&raw const __sheap, &raw const _stack_start);
    let mut at = start;
    // SAFETY: it stays between the two, which is memory that is always there to read.
    while at < end && unsafe { at.read_volatile() } == PAINT {
        at = at.wrapping_add(1);
    }
    (at.addr() - start.addr()) as u32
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

/// What all of it shares.
struct Bench {
    jobs: Runner<Order<Work>, update::Found, 2>,
    /// How the last job ended.
    ending: Cell<Option<Ending>>,
    /// The size of its future.
    job: Cell<usize>,
    /// What the last update has to say to the person.
    to_say: Cell<Option<&'static str>>,
}

struct Parts {
    shared: &'static Shared,
    keeper: &'static card::Keeper,
    identity: Identity,
    mailbox: Peri<'static, IPCC>,
    display: display::Wires,
    keys: keys::Wires,
}

#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    let keeper: &card::Keeper = defmt::unwrap!(singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    let Board { identity, mailbox, display, keys, .. } = board;
    interrupt::LCD.set_priority(interrupts::TASKS);
    let parts = Parts { shared, keeper, identity, mailbox, display, keys };
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, keeper, identity, mailbox, display, keys } = parts;
    let panel = identity.panel;
    let store: &Store = defmt::unwrap!(singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    let arena: &Arena = defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let machine: &Machine =
        defmt::unwrap!(singleton!(: Machine = Machine::new(identity, keeper, &shared.bluetooth, arena)));
    let updates: &Updates = defmt::unwrap!(singleton!(: Updates = Updates::new(machine, arena)));
    let bench = bench();
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, &shared.bluetooth)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    tasks.spawn(defmt::unwrap!(ending::run(store, keeper, shared)));
    let Desks { front, device, .. } = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(work(bench, Update { updates, parts: &[] }, front)));
    tasks.spawn(defmt::unwrap!(after(bench, updates, store, keeper, device)));
    let wires = interface::Wires { display, panel, bus: &shared.display_and_card, keys };
    tasks.spawn(defmt::unwrap!(show(bench, keeper, arena, wires)));
}

#[inline(never)]
fn bench() -> &'static Bench {
    defmt::unwrap!(singleton!(: Bench = Bench {
        jobs: Runner::new(),
        ending: Cell::new(None),
        job: Cell::new(0),
        to_say: Cell::new(None),
    }))
}

/// The task that has the drivers.
#[embassy_executor::task]
async fn work(bench: &'static Bench, update: Update, front: OwnDesk) {
    let mut front = front;
    loop {
        let (running, Order { work, permit, by, .. }) = bench.jobs.next().await;
        let Work::Update(work) = work else {
            bench.ending.set(Some(Ending::Failed(ProblemCode::Unsupported)));
            continue;
        };
        let (stop, tell) = (running.stop(), running.tell::<update::Found>());
        let permit = permit.as_ref().map(|permit| permit as &dyn Permit);
        let asker = Asker { permit, is_program: by == By::Agent };
        let card = front.card();
        let job = || counted(bench, update.work(&work, asker, card, stop, &tell));
        bench.ending.set(running.run(&Ticking, job).await);
    }
}

fn counted<F: Future>(bench: &Bench, job: F) -> F {
    bench.job.set(size_of::<F>());
    job
}

/// Finds out once whether the person has to be told of an update.
#[embassy_executor::task]
async fn after(
    bench: &'static Bench,
    updates: &'static Updates,
    store: &'static Store,
    keeper: &'static card::Keeper,
    device: OwnDesk,
) {
    let mut device = device;
    loop {
        if matches!(keeper.state(), State::Ready { .. })
            && let Ok(screen) = updates.screen_after(device.card(), store).await
        {
            bench.to_say.set(screen);
            return;
        }
        Timer::after_millis(200).await;
    }
}

/// As `interface.rs`, without its light, its sounds and its pauses.
#[embassy_executor::task]
async fn show(bench: &'static Bench, keeper: &'static card::Keeper, arena: &'static Arena, wires: interface::Wires) {
    let interface::Wires { display, panel, bus, keys } = wires;
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let (keys, report) = (Keys::new(keys), Report::open());
    let (mut contacts, mut trial) = (Contacts::default(), Trial::default());
    let shell = shell(keys.closed() & bit(Key::Down) != 0);
    shell.start_up(millis());
    let (mut card, mut number, mut screen) = (None, 0, 0);
    let all = arena.free();
    loop {
        Timer::after_millis(LOOKS).await;
        let state = keeper.state();
        if card.as_ref() != Some(&state) {
            shell.sd_card(sd_card(&state));
            card = Some(state);
        }
        match contacts.read(keys.closed()) {
            Some((key, true)) => {
                power::used();
                shell.down(key, millis());
            }
            Some((key, false)) => shell.up(key, millis()),
            None => shell.tick(millis()),
        }
        if bench.to_say.get().is_some_and(|name| shell.says_after_start(name)) {
            bench.to_say.set(None);
        }
        go_on(bench, shell, &mut number);
        report.arena = report.arena.max((all - arena.free()) as u32);
        report.job = bench.job.get() as u32;
        if shell.is_due()
            && let Some(picture) = shell.picture()
        {
            defmt::unwrap!(display.show(bus.take().await, picture));
            trial.shows(Instant::now());
        }
        let revision = shell.revision();
        if core::mem::replace(&mut screen, revision) != revision {
            report.shows(shell.look(0).name());
        }
        trial.goes_on(Instant::now());
    }
}

/// All that goes between the shell and the job.
fn go_on(bench: &Bench, shell: &mut Shell<System>, last: &mut u32) {
    while let Poll::Ready((number, news)) = bench.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
        let told = match news {
            News::Fact(found) => Told::Found(Found::Update(found)),
            News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
            News::Ended(_) => Told::Over(bench.ending.take().unwrap_or(Ending::Stopped)),
        };
        shell.tell(number, told);
    }
    if let Some(number) = bench.jobs.front() {
        if !shell.wants(number) {
            bench.jobs.stop(number, Why::Person);
        }
        return;
    }
    let next = shell.order(|_| {
        *last += 1;
        Some(*last)
    });
    if let Some(order) = next {
        let job = Job { number: order.number, effect: order.work.effect(), needs: Needs::NOTHING, work: order };
        defmt::unwrap!(bench.jobs.start(job).ok());
    }
}

#[inline(never)]
fn shell(was_locked: bool) -> &'static mut Shell<System> {
    let place = defmt::unwrap!(singleton!(: MaybeUninit<Shell<System>> = MaybeUninit::uninit()));
    Shell::new_in(place, System::default, Settings { was_locked, ..Settings::default() })
}

fn sd_card(state: &State) -> SdCard {
    match state {
        State::Ready { identity, .. } => SdCard::Ready { serial: identity.serial(), has_trash: false },
        State::Starting | State::Formatting => SdCard::Reading,
        State::Unread { .. } => SdCard::Bad(BadCard::Read),
        State::Empty | State::Released => SdCard::Missing,
    }
}

fn bit(key: Key) -> u8 {
    KEYS.iter().position(|each| *each == key).map_or(0, |at| 1 << at)
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}
