// SPDX-License-Identifier: GPL-3.0-only

//! The first screen and the area of updates on the real card, with their works as the firmware does them: an update that
//! goes over the restart and the updater, what the next start tells of it, the copies of the settings and the repair.
//! `cargo bundle --example update_test` makes a package of it, and scripts/update-test/run.py puts that on a card with others
//! that must be refused, presses the keys and reads the display in the emulator.
//!
//! After each job it runs a piece of its own, which is a file on the card that an update brings and the repair puts back.
//!
//! With Down held as it starts it is a device that was locked when it was turned off. Right on the first screen opens the
//! updates as a program does, because the settings that lead there in the firmware have no room beside all of this.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    future::Future,
    mem::{self, MaybeUninit},
    pin::pin,
    ptr::addr_of_mut,
    task::{Context, Poll, Waker},
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job, Needs, News, Runner, Running, Tell, Why};
use oxiflipper_area_home::{self as home, mine};
use oxiflipper_area_update as update;
use oxiflipper_card::{Seen, Step};
use oxiflipper_design::Key;
use oxiflipper_packages::{Asker, Own};
use oxiflipper_parts::{
    identity::Identity,
    keys::{Contacts, KEYS},
};
use oxiflipper_ports::{
    Card, Chosen, Files, Permit,
    mods::{self, Mods},
};
use oxiflipper_ui::{
    BadCard, Ending, Order, SdCard, Settings, Shell, Told, Work as _,
    options::Number,
    oxi::ProblemCode,
    settings::{LockAfter, StaysLit},
};
use panic_probe as _;

mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        mine: Mine = oxiflipper_area_home::Mine;
        update: Update = oxiflipper_area_update::Update;
    }
}
#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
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
#[path = "trial/errand.rs"]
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
#[path = "trial/in_flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/jobs"]
mod jobs {
    pub mod update;
}
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod ending;
}
#[path = "../src/ports"]
mod ports {
    pub mod battery;
    pub mod built;
    pub mod clock;
    pub mod files;
    pub mod machine;
    pub mod store;
    pub mod update;
}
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
#[allow(dead_code, reason = "this needs only some of it")]
mod slips;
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
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use beside::beyond;
use board::Board;
use in_flash::{InFlash, in_flash};
use keys::Keys;
use oxiflipper_modules::{Build, Manifest};
use piece::{Piece, load, piece};
use placed::Placed;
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

type System = areas::System<InFlash>;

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
    /// How long after the last key went down it came, in milliseconds.
    answer: u32,
    /// The largest future of a job, in bytes, and the most that the jobs had of the arena.
    job: u32,
    arena: u32,
    /// What nobody wrote to of the stack.
    stack_left: u32,
    /// How often the piece ran, and how often there was none to run.
    ran: u32,
    refused: u32,
}

const MARK: [u8; 16] = *b"oxi updatetest 4";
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
        *report = Self {
            mark: MARK,
            which,
            screen: [0; 32],
            screens: 0,
            answer: 0,
            job: 0,
            arena: 0,
            stack_left: 0,
            ran: 0,
            refused: 0,
        };
        report
    }

    fn shows(&mut self, name: &str, answer: u32) {
        let mut screen = [0; 32];
        for (to, from) in screen.iter_mut().zip(name.bytes()) {
            *to = from;
        }
        (self.screen, self.screens, self.answer) = (screen, self.screens + 1, answer);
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

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    identity: Identity,
    mailbox: Peri<'static, IPCC>,
    display: display::Wires,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    let Board { identity, card, mailbox, display, keys, .. } = board;
    interrupt::LCD.set_priority(interrupts::TASKS);
    let parts = Parts { shared, card, identity, mailbox, display, keys };
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, identity, mailbox, display, keys } = parts;
    let panel = identity.panel;
    let arena = the_arena();
    let (keeper, store) = (keeper(card, shared, arena), the_store(shared, arena));
    let (updates, machine) = updates(identity, store, keeper, arena, shared);
    let desk = desk();
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    tasks.spawn(defmt::unwrap!(ending::run(store, keeper, shared)));
    let Desks { front, device, .. } = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(hands(desk, updates, front, arena, keeper)));
    display::start(display, &shared.display_and_card, panel);
    let seat = Seat { keys: Keys::new(keys), keeper, store, arena, device, updates, desk };
    tasks.spawn(defmt::unwrap!(interface(seat)));
}

/// Each is made apart from the first task, as in the firmware.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

#[inline(never)]
fn the_store(shared: &'static Shared, arena: &'static Arena) -> &'static Store {
    defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core))
}

#[inline(never)]
fn the_arena() -> &'static Arena {
    defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())))
}

#[inline(never)]
fn updates(
    identity: Identity,
    store: &'static Store,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
    shared: &'static Shared,
) -> (&'static Updates, &'static Machine) {
    let machine: &Machine =
        defmt::unwrap!(singleton!(: Machine = Machine::new(identity, store, keeper, shared.bluetooth, arena, shared)));
    let own = Own { store, chosen: &Settled };
    (defmt::unwrap!(singleton!(: Updates = Updates::new(machine, own, arena, piece::needed(NO_PARTS)))), machine)
}

/// All of its code is in the flash, but for the piece.
const NO_PARTS: Manifest = Manifest { build: Build([0; 16]), lent: &[], modules: &[] };

struct Errand;
piece!(Errand, "trial.piece", owns "firmware/examples/trial/errand.rs");

// SAFETY: it leaves nothing behind but a number.
unsafe impl Piece for Errand {
    type Job<'j> = u32;
    type Done = u32;

    async fn perform(asked: Self::Job<'_>) -> u32 {
        errand::answer(asked)
    }
}

/// Nobody sets anything while this runs, so the store has all of it.
struct Settled;

impl Chosen for Settled {
    fn keep_now(&self) {}

    fn poll_kept(&self, _: &mut Context<'_>) -> Poll<()> {
        Poll::Ready(())
    }

    fn restored(&self) {}
}

/// Between the one who has the shell and the one who has the card.
struct Desk {
    runner: Runner<(), slips::Found, 4>,
    doing: RefCell<Option<Order<slips::Work>>>,
    ending: Cell<Option<Ending>>,
    /// The size of the last job.
    job: Cell<usize>,
    /// How often the piece ran, and how often there was none.
    ran: Cell<u32>,
    refused: Cell<u32>,
}

#[inline(never)]
fn desk() -> &'static Desk {
    defmt::unwrap!(singleton!(: Desk = Desk {
        runner: Runner::new(),
        doing: RefCell::new(None),
        ending: Cell::new(None),
        job: Cell::new(0),
        ran: Cell::new(0),
        refused: Cell::new(0),
    }))
}

#[embassy_executor::task]
async fn hands(
    desk: &'static Desk,
    updates: &'static Updates,
    front: OwnDesk,
    arena: &'static Arena,
    keeper: &'static card::Keeper,
) {
    let mut front = front;
    loop {
        let (running, ()) = desk.runner.next().await;
        let Some(order) = desk.doing.take() else { continue };
        let ending = Cell::new(Ending::Failed(ProblemCode::Busy));
        let (card, order, running) = (front.card(), &order, &running);
        // As large as the largest work, and only there while one goes on.
        let placed = Placed::new(arena, || {
            counted(desk, async {
                ending.set(job(running, order, updates, card).await.unwrap_or(Ending::Stopped));
            })
        });
        if let Some(work) = placed {
            work.await;
        }
        desk.ending.set(Some(ending.get()));
        let answer = match load::<Errand>(arena, keeper).await {
            Ok(code) => code.perform(desk.ran.get()).await,
            Err(_) => {
                desk.refused.update(|times| times + 1);
                continue;
            }
        };
        desk.ran.set(answer);
    }
}

fn counted<F: Future>(desk: &Desk, job: F) -> F {
    desk.job.set(size_of::<F>());
    job
}

async fn job(
    running: &Running<'_, (), slips::Found, 4>,
    order: &Order<slips::Work>,
    updates: &Updates,
    card: &dyn Card,
) -> Option<Ending> {
    macro_rules! of_the_lists {
        ($area:ident, $of:ident, $work:ident) => {{
            let mut found = heapless::Vec::<$of::Found, 24>::new();
            let (files, mods) = (&mut Files::new(card), &mut Mods::new(&NoMods));
            let give = &mut |new| _ = found.push(new);
            let done = running.run(&Ticking, || $of::run(files, mods, $work, &has_screen, give)).await?;
            let telling = order.work.telling::<home::$area>(running.tell());
            let tell = Tell::new(&telling);
            for found in found {
                tell.fact(found).await;
            }
            Some(done.map_or_else(Ending::Failed, |()| Ending::Done))
        }};
    }
    let work = &order.work;
    match (work.look::<home::Home>(), work.look::<home::Mine>(), work.look::<update::Update>()) {
        (Some(work), ..) => of_the_lists!(Home, home, work),
        (_, Some(work), _) => of_the_lists!(Mine, mine, work),
        (.., Some(work)) => {
            let permit = order.permit.as_ref().map(|permit| permit as &dyn Permit);
            let telling = order.work.telling::<update::Update>(running.tell());
            let (asker, tell) = (Asker { permit, program: None }, Tell::new(&telling));
            running.run(&Ticking, || jobs::update::work(work, updates, asker, card, running.stop(), &tell)).await
        }
        _ => Some(Ending::Failed(ProblemCode::Unsupported)),
    }
}

fn has_screen(name: &str) -> bool {
    System::has_screen(name)
}

/// Nobody sets anything here, so the store always has all of it.
struct NothingChosen;

impl Chosen for NothingChosen {
    fn keep_now(&self) {}

    fn poll_kept(&self, _: &mut Context<'_>) -> Poll<()> {
        Poll::Ready(())
    }

    fn restored(&self) {}
}

/// There are no apps on this card.
struct NoMods;

impl mods::Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut mods::Ask<'_>) -> Poll<Result<mods::Answer, mods::Trouble>> {
        Poll::Ready(Err(mods::Trouble::NotFound))
    }

    fn give_up(&self) {}
}

/// What the interface has.
struct Seat {
    keys: Keys,
    keeper: &'static card::Keeper,
    store: &'static Store,
    arena: &'static Arena,
    device: OwnDesk,
    updates: &'static Updates,
    desk: &'static Desk,
}

/// As `src/interface.rs`, without its light, its sounds and its pauses.
#[embassy_executor::task]
async fn interface(seat: Seat) {
    let Seat { keys, keeper, store, arena, mut device, updates, desk } = seat;
    let report = Report::open();
    let (mut contacts, mut trial) = (Contacts::default(), Trial::default());
    let shell = shell(arena, keys.closed() & bit(Key::Down) != 0);
    let mut listener = defmt::unwrap!(keeper.listen());
    shell.start_up(millis());
    let (mut has_card, mut number, mut revision, mut pressed) = (false, 0, 0, millis());
    let all = arena.free();
    loop {
        Timer::after_millis(LOOKS).await;
        if let Some(seen) = at_once(listener.next()) {
            let is_first = matches!(seen, Seen::Ready { .. }) && !mem::replace(&mut has_card, true);
            if is_first {
                _ = updates.untold(device.card(), store).await;
            }
            shell.sd_card(sd_card(seen));
            if is_first {
                shell.welcome();
            }
        }
        match contacts.read(keys.closed()) {
            Some((key, true)) => {
                power::used(Instant::now());
                pressed = millis();
                if key == Key::Right && is_first(shell.look(0).name()) {
                    defmt::unwrap!(shell.open("update", None).ok(), "it is there");
                } else {
                    shell.down(key, millis());
                }
            }
            Some((key, false)) => shell.up(key, millis()),
            None => shell.tick(millis()),
        }
        go_on(desk, shell, &mut number);
        report.arena = report.arena.max((all - arena.free()) as u32);
        report.job = report.job.max(desk.job.get() as u32);
        (report.ran, report.refused) = (desk.ran.get(), desk.refused.get());
        if shell.is_due()
            && let Some(picture) = shell.picture()
        {
            display::show(picture).await;
            trial.shows(Instant::now());
        }
        let now = shell.revision();
        if mem::replace(&mut revision, now) != now {
            report.shows(shell.look(0).name(), millis() - pressed);
        }
        trial.goes_on(Instant::now());
    }
}

/// All that goes between the shell and the job.
fn go_on(desk: &Desk, shell: &mut Shell<System>, last: &mut u32) {
    while let Some((number, news)) = at_once(desk.runner.news()) {
        let told = match news {
            News::Fact(found) => Told::Found(found),
            News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
            News::Ended(_) => Told::Over(desk.ending.take().unwrap_or(Ending::Stopped)),
        };
        shell.tell(number, told);
    }
    if let Some(number) = desk.runner.front() {
        if !shell.wants(number) {
            desk.runner.stop(number, Why::Person);
        }
        return;
    }
    let next = shell.order(|_| {
        *last += 1;
        Some(*last)
    });
    let Some(order) = next else { return };
    let (number, effect) = (order.number, order.work.effect());
    let Ok(order) = shell.whole(order) else {
        shell.tell(number, Told::Over(Ending::Stopped));
        return;
    };
    desk.doing.replace(Some(order));
    let job = Job { number, effect, needs: Needs::NOTHING, work: () };
    defmt::assert!(desk.runner.start(job).is_ok(), "the one before is over");
}

/// Made here and not in the task, as in `src/interface.rs`. It stays in the arena, because the driver of
/// Bluetooth leaves too little of the RAM for it and the stack.
#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is in a block of its own")]
fn shell(arena: &'static Arena, was_locked: bool) -> &'static mut Shell<System> {
    let block = defmt::unwrap!(arena.block(Layout::new::<MaybeUninit<Shell<System>>>()));
    // SAFETY: the block is as large as this and lies as it has to, nothing has to be in it, and it is never given back.
    let place = unsafe { block.start().cast::<MaybeUninit<Shell<System>>>().as_mut() };
    mem::forget(block);
    let mut settings = Settings { was_locked, ..Settings::default() };
    // The first start is over.
    settings.home.start = Number::near(i32::MAX);
    // On a busy computer, the script can be slower than any person.
    (settings.display.stays_lit, settings.lock.after) = (StaysLit::Minutes10, LockAfter::Never);
    let shell = Shell::new_in(place, || System::new(in_flash(arena)), settings);
    shell.sd_card(SdCard::Reading);
    shell
}

fn sd_card(seen: Seen) -> SdCard {
    match seen {
        Seen::Missing => SdCard::Missing,
        Seen::Reading => SdCard::Reading,
        Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
        Seen::Bad(step) => SdCard::Bad(match step {
            Step::Start => BadCard::Start,
            Step::Read => BadCard::Read,
            Step::FileSystem => BadCard::FileSystem,
        }),
    }
}

/// The value, when it is there already.
fn at_once<T>(future: impl Future<Output = T>) -> Option<T> {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => Some(value),
        Poll::Pending => None,
    }
}

/// Whatever tab is on.
fn is_first(screen: &str) -> bool {
    screen.starts_with("home")
}

fn bit(key: Key) -> u8 {
    KEYS.iter().position(|each| *each == key).map_or(0, |at| 1 << at)
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}
