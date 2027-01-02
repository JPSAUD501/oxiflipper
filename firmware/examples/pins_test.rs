// SPDX-License-Identifier: GPL-3.0-only

//! The jobs of the pins over the drivers of the header: the area, its shell and its jobs begin as the catalog begins
//! them, and the keys are the real ones. scripts/pins-test/run.py puts them on trial in the emulator. No pin is taken for
//! that: the script presses the keys, reads what the screen says in the memory, and leaves a line there for what no key
//! can do, such as another job that wants a pin, or what a program asks for.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    alloc::Layout,
    cell::{Cell, UnsafeCell},
    fmt::{self, Write},
    future::pending,
    mem::{self, MaybeUninit},
    ops::Deref,
    pin::pin,
    ptr,
    sync::atomic::{
        AtomicPtr, AtomicU32,
        Ordering::{Relaxed, SeqCst},
        fence,
    },
    task::{Context, Poll, Waker},
};

use cortex_m::{asm as cpu, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    interrupt,
    interrupt::InterruptExt,
    pac::{self, gpio::vals::Pupdr},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{End, Job, News, Runner, Tell, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_pins::{
    self as area, Listen, Parts, UartParts, WiredParts, keep_five_volts, perform, perform_uart, perform_wired,
};
use oxiflipper_card::Seen;
use oxiflipper_header::{self as wired, Pin};
use oxiflipper_parts::{
    charger::{self, ADDRESS, STATE},
    keys::Contacts,
};
use oxiflipper_ports::{Files, Permit, Slot};
use oxiflipper_protocol::{
    oxi::{Effect, ProblemCode, Request, ScreenContent},
    read,
};
use oxiflipper_ui::{
    Ending, Needs, Order, Place, SdCard, Settings, Shell, Ticket, Told, Work as _,
    settings::{LockAfter, StaysLit},
};
use oxiflipper_usb::{By, Serial};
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
#[path = "trial/in_flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
    pub mod card;
    pub mod condition;
}
#[path = "../src/ports"]
mod ports {
    pub mod bridge;
    pub mod clock;
    pub mod files;
    pub mod modules;
    pub mod pins;
    pub mod power;
    pub mod reader;
    pub mod serial_ear;
    pub mod wires;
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
#[allow(dead_code, reason = "this needs only some of it")]
mod rooms;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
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

use arena::Arena;
use header::{
    edges, five_volts, modules,
    owner::{Ask, Brings, Loan, Wish},
    serial::Which,
};
use in_flash::{InFlash, in_flash};
use keys::Keys;
use placed::Placed;
use platform::cable::{Claim, CommandLine, Guest, Role, Stage, Users};
use ports::{
    bridge::{Adapter, job::Wired as Bridges},
    clock::Ticking,
    files::{Desks, OwnDesk},
    modules::Plugged,
    pins::Kept,
    power::Given,
    reader::DoorPort,
    serial_ear::Ear,
    wires::{self, TwoWires},
};
use shared::Shared;

mod catalog {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        pins: Pins = oxiflipper_area_pins::Pins;
    }
}

type System = catalog::System<InFlash>;
type Held = rooms::Erased<()>;

/// For whoever wants the pins meanwhile. It is on every board like that, in both languages.
const NAME: &str = "GPIO";
const DEVICE: Option<&str> = Some("pins-1");

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Lines that run.py left, and lines that are done.
    asked: AtomicU32,
    done: AtomicU32,
    /// It is odd while something here is written.
    version: AtomicU32,
    /// The largest of each kind of job, in bytes: of the pins, of what is wired, and 5 V.
    sizes: [AtomicU32; 4],
    /// How much of the stack was never used, in bytes.
    stack_left: AtomicU32,
    /// What is on the screen, what the last line gave, and what the last job of a program gave.
    screen: Page<2048>,
    answer: Page<256>,
    gave: Page<2560>,
    line: UnsafeCell<[u8; 1024]>,
}

#[repr(C)]
struct Page<const ROOM: usize> {
    length: AtomicU32,
    text: UnsafeCell<[u8; ROOM]>,
}

// SAFETY: only the task of the screens reaches what is not an atomic, and run.py writes the line while it does not look.
unsafe impl Sync for Report {}

/// It is too large for the memory that is always there, so it lies in the arena, as the shell and its jobs do.
struct InTheArena(AtomicPtr<Report>);

static REPORT: InTheArena = InTheArena(AtomicPtr::new(ptr::null_mut()));

impl InTheArena {
    /// The first thing that is done. Apart from it, so that what this takes of the stack is free again.
    #[inline(never)]
    fn lie_in(&self, arena: &'static Arena) {
        let new = Report {
            mark: *b"oxi pins test 1\0",
            asked: AtomicU32::new(0),
            done: AtomicU32::new(0),
            version: AtomicU32::new(0),
            sizes: [const { AtomicU32::new(0) }; 4],
            stack_left: AtomicU32::new(0),
            screen: Page::new(),
            answer: Page::new(),
            gave: Page::new(),
            line: UnsafeCell::new([0; 1024]),
        };
        self.0.store(place(arena).write(new), Relaxed);
    }
}

impl Deref for InTheArena {
    type Target = Report;

    fn deref(&self) -> &Report {
        // SAFETY: `begin` puts it there before anything else, for good.
        defmt::unwrap!(unsafe { self.0.load(Relaxed).as_ref() })
    }
}

/// Room for one of these in the arena, and nobody else's from then on.
#[expect(clippy::mut_from_ref, reason = "it is in a block of its own")]
fn place<T>(arena: &'static Arena) -> &'static mut MaybeUninit<T> {
    let block = defmt::unwrap!(arena.block(Layout::new::<T>()));
    let mut place = block.start().cast::<MaybeUninit<T>>();
    mem::forget(block);
    // SAFETY: the block is as large as one and lies as one has to. It is never given back, so nobody else gets it.
    unsafe { place.as_mut() }
}

impl<const ROOM: usize> Page<ROOM> {
    const fn new() -> Self {
        Self { length: AtomicU32::new(0), text: UnsafeCell::new([0; ROOM]) }
    }

    /// What does not fit is not there.
    fn say(&self, what: impl FnOnce(&mut dyn Write) -> fmt::Result) {
        REPORT.version.fetch_add(1, Relaxed);
        fence(SeqCst);
        // SAFETY: only one task writes here, and nothing here waits meanwhile.
        let mut pen = Pen { room: unsafe { &mut *self.text.get() }, length: 0 };
        _ = what(&mut pen);
        self.length.store(pen.length as u32, Relaxed);
        fence(SeqCst);
        REPORT.version.fetch_add(1, Relaxed);
    }
}

struct Pen<'r> {
    room: &'r mut [u8],
    length: usize,
}

impl Write for Pen<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let place = self.room.get_mut(self.length..self.length + text.len()).ok_or(fmt::Error)?;
        place.copy_from_slice(text.as_bytes());
        self.length += text.len();
        Ok(())
    }
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// How long the stack is, in words.
const STACK: usize = 8 * 1024;
// So the other one only has to do until then: see build.rs.
core::arch::global_asm!(".global _least_stack", ".set _least_stack, 0");
/// What nobody used of it yet.
const PAINT: u32 = 0xcccc_cccc;

/// The stack is in the part of the RAM that is for what comes and goes: made for size, the program takes more of it than the
/// rest of the RAM has beside what the drivers and the jobs hold.
static END_OF_STACK: AtomicPtr<u32> = AtomicPtr::new(ptr::null_mut());
static ARENA: AtomicPtr<Arena> = AtomicPtr::new(ptr::null_mut());

#[cortex_m_rt::entry]
fn main() -> ! {
    let arena: &'static mut Arena = defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())));
    ARENA.store(arena, Relaxed);
    let end = place::<[u64; STACK / 2]>(the_arena()).as_mut_ptr().cast::<u32>();
    END_OF_STACK.store(end, Relaxed);
    // SAFETY: the block is only for this, and nobody comes back to what is on the stack until now.
    unsafe {
        (0..STACK).for_each(|at| end.add(at).write_volatile(PAINT));
        cpu::bootstrap(end.add(STACK), go as *const u32)
    }
}

extern "C" fn go() -> ! {
    start();
    loop {
        cpu::wfi();
    }
}

fn the_arena() -> &'static Arena {
    // SAFETY: `main` puts it there before anything else, for good, and nobody changes it by itself.
    defmt::unwrap!(unsafe { ARENA.load(Relaxed).as_ref() })
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = board::Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(shared, board.card, board.keys)));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// A work, on its way to who does it.
struct Task {
    order: Order<slips::Work>,
    /// What goes on beside the screen has nothing of its area.
    held: Option<Held>,
}

/// Where the job in front runs, and the switch beside it.
struct Lane {
    jobs: Runner<Task, slips::Found, 2>,
    /// What the last job had of its area, on the way back.
    held: Cell<Option<(Place, Held)>>,
    /// How the last job ended.
    ended: Cell<Result<(), ProblemCode>>,
}

impl Lane {
    fn new() -> Self {
        Self { jobs: Runner::new(), held: Cell::new(None), ended: Cell::new(Ok(())) }
    }
}

const FRONT: usize = 0;
const BESIDE: usize = 1;

struct Room {
    shared: &'static Shared,
    lanes: [Lane; 2],
    users: &'static Users,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(shared: &'static Shared, card: board::Card, keys: keys::Wires) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let keeper = keeper(card, shared);
    let users: &Users = defmt::unwrap!(singleton!(: Users = Users::new()));
    let arena = the_arena();
    arena.share();
    REPORT.lie_in(arena);
    let adapter: &Adapter<Quiet> = defmt::unwrap!(singleton!(: Adapter<Quiet> = Adapter::new(users, DEVICE, Quiet)));
    let lanes = [Lane::new(), Lane::new()];
    let room: &Room = defmt::unwrap!(singleton!(: Room = Room { shared, lanes, users, keeper, arena }));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    for port in Which::ALL {
        tasks.spawn(defmt::unwrap!(modules::run(port, shared)));
    }
    tasks.spawn(defmt::unwrap!(platform::cable::run(users, &shared.cable, arena, &Quiet)));
    tasks.spawn(defmt::unwrap!(look_for_cables(users, shared)));
    let Desks { front: desk, .. } = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(front(room, desk, adapter)));
    tasks.spawn(defmt::unwrap!(beside(room)));
    tasks.spawn(defmt::unwrap!(screens(room, keys)));
}

#[embassy_executor::task]
async fn look_for_cables(users: &'static Users, shared: &'static Shared) {
    loop {
        if let Ok(state) = shared.bus.read(ADDRESS, STATE).await {
            users.plugged(charger::State::read(state).has_cable());
        }
        select(Timer::after_secs(2), users.doubted()).await;
    }
}

/// The usual role on the cable, and that of another job that wants it.
struct Quiet;

impl CommandLine for Quiet {
    async fn session(&self, _: &mut Serial<'_>, _: &Guest<'_>) {
        pending().await
    }
}

impl Role for Quiet {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        let session = async |port: &mut Serial<'_>, guest: &Guest<'_>| self.session(port, guest).await;
        Placed::new(arena, || usb::command_line(stage, DEVICE, session))
    }
}

/// Notes how large the job is.
fn sized<F>(kind: usize, job: F) -> F {
    if let Some(size) = REPORT.sizes.get(kind) {
        size.fetch_max(size_of::<F>() as u32, Relaxed);
    }
    job
}

/// The job of the screen that is on, over the drivers. Each one has its ports for itself, but for the adapter, whose place
/// on the cable stays for a moment after it.
#[embassy_executor::task]
async fn front(room: &'static Room, desk: OwnDesk, adapter: &'static Adapter<Quiet>) {
    let mut desk = desk;
    let mut bridge = Bridges::new(&adapter.between, adapter);
    let Lane { jobs, held: back, ended } = &room.lanes[FRONT];
    loop {
        let (running, Task { order: Order { work: given, permit, place, .. }, held }) = jobs.next().await;
        let (Some(work), Some(mut held)) = (given.look::<area::Pins>(), held) else {
            ended.set(Err(ProblemCode::Unsupported));
            continue;
        };
        let part = given.part().map_or(0, |part| part.part);
        let has = |needs| work.needs().and(needs).is_none();
        let mut bench = if has(Needs::INFRARED) { Some(room.shared.bench.take().await) } else { None };
        let mut speaker = if has(Needs::SPEAKER) { Some(room.shared.speaker.take().await) } else { None };
        let bench = bench.as_mut().map(|bench| Brings::bench(bench));
        let speaker = speaker.as_mut().map(|speaker| Brings::speaker(speaker));
        let brings = match (bench, speaker) {
            (Some(bench), Some(speaker)) => Some(bench.and(speaker)),
            (one, None) | (None, one) => one,
        };
        let permit = permit.as_ref().map(|permit| permit as &dyn Permit);
        let telling = given.telling::<area::Pins>(running.tell());
        let (stop, tell) = (running.stop(), Tell::new(&telling));
        let mut power = Given::to_person(room.shared);
        let done = if part == 0 {
            let kept = Kept::new(NAME, brings);
            let parts = Parts {
                pins: &mut &kept,
                power: &mut power,
                modules: &Plugged,
                slot: Slot::new(desk.card()),
                clock: &Ticking,
            };
            let job = running.run(&Ticking, || sized(0, perform(work, parts, permit, stop, &tell)));
            match select(job, kept.keep()).await {
                Either::First(done) => done,
                Either::Second(_) => None,
            }
        } else if part == 2 {
            let parts = UartParts { bridge: &mut bridge, ear: &mut Ear::default(), clock: &Ticking, change: &|| None };
            running.run(&Ticking, || sized(2, perform_uart(work, parts, permit, stop, &tell))).await
        } else {
            let chips = wires::Desk::new();
            let work_of_chips = pin!(None);
            let news = edges::News::new();
            // SAFETY: both are of this work, which drops them.
            let mut reader = unsafe { DoorPort::new(brings, &news) };
            let parts = WiredParts {
                power: &mut power,
                wires: &mut TwoWires::new(&chips, work_of_chips, wires::work),
                reader: &mut reader,
                files: Files::new(desk.card()),
                clock: &Ticking,
            };
            let held = defmt::unwrap!(held.held::<area::Pins>());
            running.run(&Ticking, || sized(1, perform_wired(work, parts, held, permit, stop, &tell))).await
        };
        back.set(Some((place, held)));
        ended.set(done.unwrap_or(Err(ProblemCode::Failed)));
    }
}

/// The switch of 5 V, whatever is on the screen.
#[embassy_executor::task]
async fn beside(room: &'static Room) {
    let Lane { jobs, ended, .. } = &room.lanes[BESIDE];
    loop {
        let (running, Task { order, .. }) = jobs.next().await;
        let permit = order.permit.as_ref().map(|permit| permit as &dyn Permit);
        let telling = order.work.telling::<area::Pins>(running.tell());
        let (stop, tell) = (running.stop(), Tell::new(&telling));
        let mut power = Given::to_person(room.shared);
        let done = running.run(&Ticking, || sized(3, keep_five_volts(&mut power, permit, stop, &Ticking, &tell))).await;
        ended.set(done.unwrap_or(Err(ProblemCode::Failed)));
    }
}

/// In the arena, because the RAM that is always there has no room for it here. Not in the task, which would need the room
/// for it on the stack each time that it runs.
#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is in a block of its own")]
fn shell(arena: &'static Arena) -> &'static mut Shell<System> {
    let mut settings = Settings::default();
    settings.lock.after = LockAfter::Never;
    settings.display.stays_lit = StaysLit::Always;
    Shell::new_in(place(arena), || System::new(in_flash(arena)), settings)
}

struct Device {
    room: &'static Room,
    shell: &'static mut Shell<System>,
    /// The job of each lane.
    going: [Option<(u32, Effect)>; 2],
    /// What a program asked for while the last job of the screen before is on its way out.
    next: Option<Order<Ticket>>,
    jobs: u32,
    /// The last job that a program asked for.
    asked: Option<u32>,
    others: Others,
    listens: Option<Listen>,
}

/// Somebody else who wants a pin or the cable.
#[derive(Default)]
struct Others {
    wish: Option<Wish>,
    loan: Option<Loan>,
    cable: Option<Claim<'static>>,
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}

/// Keys and time go in, as in the firmware, and what the screens want done goes to the lanes. Nothing goes to the display.
#[embassy_executor::task]
async fn screens(room: &'static Room, keys: keys::Wires) {
    let (keys, mut contacts) = (Keys::new(keys), Contacts::default());
    let mut card = defmt::unwrap!(room.keeper.listen());
    let shell = shell(room.arena);
    let mut device = Device {
        room,
        shell,
        going: [None; 2],
        next: None,
        jobs: 0,
        asked: None,
        others: Others::default(),
        listens: None,
    };
    let mut said = Instant::MIN;
    loop {
        if let Either::First(seen) = select(card.next(), Timer::after_millis(10)).await {
            device.shell.sd_card(match seen {
                Seen::Missing | Seen::Bad(_) => SdCard::Missing,
                Seen::Reading => SdCard::Reading,
                Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
            });
        }
        match contacts.read(keys.closed()) {
            Some((key, true)) => device.shell.down(key, millis()),
            Some((key, false)) => device.shell.up(key, millis()),
            None => device.shell.tick(millis()),
        }
        device.shell.condition = Some(platform::condition::now(&device.shell.settings.clock));
        device.obey();
        device.others.look();
        [FRONT, BESIDE].into_iter().for_each(|lane| device.hear(lane));
        device.work();
        // It is drawn all the same, because the jobs have to bear that.
        _ = device.shell.picture();
        if said.elapsed() > Duration::from_millis(100) {
            said = Instant::now();
            REPORT.stack_left.store(stack_left(), Relaxed);
            device.say_screen();
        }
    }
}

impl Device {
    /// Stops what nobody wants any more, and begins what somebody does.
    fn work(&mut self) {
        for (lane, going) in self.room.lanes.iter().zip(self.going) {
            if let Some((number, effect)) = going
                && !self.shell.wants(number)
            {
                lane.jobs.stop(number, if effect == Effect::Sends { Why::LetGo } else { Why::Person });
            }
        }
        if self.going[FRONT].is_none() {
            let number = self.jobs + 1;
            if let Some(order) = self.next.take().or_else(|| self.shell.order(|_| Some(number))) {
                self.jobs = order.number;
                self.start(order);
            }
        }
        if self.going[BESIDE].is_none() {
            let number = self.jobs + 1;
            if let Some(order) = self.shell.order_beside(|_, _| Some(number)) {
                self.jobs = number;
                self.start(order);
            }
        }
        // Where the person wants a module to be looked for.
        let listens = self.shell.app().options.pins.modules_listen;
        if self.listens != Some(listens) {
            self.listens = Some(listens);
            modules::listen(match listens {
                Listen::First => Some(Which::Usart),
                Listen::Second => Some(Which::Lpuart),
                Listen::Off => None,
            });
        }
    }

    fn start(&mut self, order: Order<Ticket>) {
        let (number, effect, needs) = (order.number, order.work.effect(), order.work.needs());
        let Ok(order) = self.shell.whole(order) else { return };
        if order.work.look::<home::Home>().is_some() {
            // The first screen has nothing here.
            if let Some(found) = order.work.found::<home::Home>(home::Found::Row(home::Seen::Count(0))) {
                self.shell.tell(order.number, Told::Found(found));
            }
            self.shell.tell(order.number, Told::Over(Ending::Done));
            return;
        }
        let lane = if order.beside.is_some() { BESIDE } else { FRONT };
        self.going[lane] = Some((number, effect));
        let held = if lane == FRONT { self.shell.lend(order.place) } else { None };
        let job = Job { number, effect, needs, work: Task { order, held } };
        defmt::unwrap!(self.room.lanes[lane].jobs.start(job).ok());
    }

    fn hear(&mut self, lane: usize) {
        let Lane { jobs, held, ended } = &self.room.lanes[lane];
        while let Poll::Ready((number, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(found),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(End { why, .. }) => {
                    self.going[lane] = None;
                    Told::Over(match (why, ended.get()) {
                        (Some(_), _) => Ending::Stopped,
                        (None, Ok(())) => Ending::Done,
                        (None, Err(code)) => Ending::Failed(code),
                    })
                }
            };
            if let Some((place, held)) = held.take() {
                self.shell.give_back(place, held);
            }
            let is_over = matches!(told, Told::Over(_));
            self.shell.tell(number, told);
            if is_over && self.asked == Some(number) {
                self.asked = None;
                let found = self.shell.found();
                REPORT.gave.say(|text| write!(text, "{:?} {found:?}", ended.get()));
            }
        }
    }

    /// Its name, its title, and a line for each row or line.
    fn say_screen(&mut self) {
        let shell = &mut *self.shell;
        REPORT.screen.say(|text| {
            let (mut first, mut count) = (0, 1);
            while first < count {
                shell.look(first).lend(|screen| {
                    if first == 0 {
                        writeln!(text, "{}\n{}", screen.name, screen.title.map_or("", |title| title.text))?;
                    }
                    match &screen.content {
                        ScreenContent::Rows(rows) => {
                            for row in rows.rows {
                                let mark = if row.is_selected { "> " } else { "" };
                                writeln!(text, "{mark}{}: {}", row.text.map_or("", |text| text.text), row.value)?;
                            }
                            (first, count) = (first + rows.rows.len().max(1), rows.count as usize);
                        }
                        ScreenContent::Lines(lines) => {
                            for line in lines.lines {
                                writeln!(text, "{}", line.text)?;
                            }
                            count = 0;
                        }
                        ScreenContent::Unknown => count = 0,
                    }
                    Ok(())
                })?;
            }
            Ok(())
        });
    }

    /// What run.py left, if there is something.
    fn obey(&mut self) {
        let asked = REPORT.asked.load(Relaxed);
        if asked == REPORT.done.load(Relaxed) {
            return;
        }
        // SAFETY: run.py wrote it before it counted, and waits until this is done.
        let line = unsafe { &*REPORT.line.get() };
        let line = line.split(|byte| *byte == 0).next().unwrap_or_default();
        let line = core::str::from_utf8(line).unwrap_or_default();
        let mut words = line.split_ascii_whitespace();
        let what = words.next().unwrap_or_default();
        let one = words.next().unwrap_or_default();
        let is_over = line.ends_with("over");
        match what {
            "open" => {
                let opened = self.shell.open(one, None);
                REPORT.answer.say(|text| write!(text, "{opened:?}"));
            }
            "debug" => {
                self.shell.settings.system.debug = one == "on";
                REPORT.answer.say(|text| write!(text, "ok"));
            }
            "ask" => self.ask(one),
            "other" => {
                let pin = Pin::ALL.into_iter().find(|pin| one.parse() == Ok(pin.number()));
                let asked = Ask::new("other", pin.map_or(wired::Parts::NOTHING, wired::Parts::pin));
                let asked = asked.taking_over(is_over).lend();
                REPORT.answer.say(|text| match &asked {
                    Ok(_) => write!(text, "ok"),
                    Err(taken) => write!(text, "{:?} has it", taken.by.as_str()),
                });
                self.others.wish = asked.ok();
            }
            "cable" => {
                let by = if is_over { By::Person } else { By::Program };
                let claim = self.room.users.claim("other", by, &Quiet);
                REPORT.answer.say(|text| write!(text, "{:?}", claim.as_ref().map(|_| ())));
                self.others.cable = claim.ok();
            }
            "others" => {
                let Others { wish, loan, cable } = &self.others;
                let (waits, has, cable) = (wish.is_some(), loan.is_some(), cable.as_ref().map(Claim::state));
                REPORT.answer.say(|text| write!(text, "waits {waits}, has {has}, cable {cable:?}"));
            }
            "leave" => {
                self.others = Others::default();
                REPORT.answer.say(|text| write!(text, "ok"));
            }
            // What the charger says when too much is drawn. The emulator's has nothing that can draw it.
            "short" => {
                let seen = wired::Seen { feeds: false, has_cable: false, has_fault: true, millivolts: 3_900 };
                five_volts::look(Some(seen), None);
                five_volts::look(Some(wired::Seen { has_fault: false, ..seen }), None);
                REPORT.answer.say(|text| write!(text, "ok"));
            }
            "card" => {
                let number = |word: Option<&str>| word.and_then(|word| word.parse().ok());
                let value = u64::from_str_radix(one, 16).unwrap_or(0);
                let count = number(words.next()).unwrap_or(0);
                let (without, both) = match words.next() {
                    Some("without") => (number(words.next()), None),
                    Some("both") => (None, number(words.next())),
                    _ => (None, None),
                };
                show_card(value, count, without, both);
                REPORT.answer.say(|text| write!(text, "ok"));
            }
            _ => REPORT.answer.say(|text| write!(text, "what?")),
        }
        REPORT.done.store(asked, Relaxed);
    }

    /// A program asks for this, with the message as it comes over the link.
    fn ask(&mut self, message: &str) {
        let mut bytes = [0; 512];
        let mut count = 0;
        for (place, pair) in bytes.iter_mut().zip(message.as_bytes().chunks(2)) {
            let pair = core::str::from_utf8(pair).unwrap_or_default();
            *place = u8::from_str_radix(pair, 16).unwrap_or_default();
            count += 1;
        }
        let mut request = Request::default();
        let understood = read(&bytes[..count], &mut request).is_ok();
        let number = self.jobs + 1;
        let begun = if understood { self.shell.ask(number, &request, None) } else { Err(ProblemCode::Invalid) };
        REPORT.gave.say(|_| Ok(()));
        REPORT.answer.say(|text| write!(text, "{:?}", begun.as_ref().map(|_| ())));
        if let Ok(order) = begun {
            (self.jobs, self.asked, self.next) = (number, Some(number), Some(order));
        }
    }
}

impl Others {
    /// It lets go as soon as somebody takes it over.
    fn look(&mut self) {
        match self.wish.as_mut().map(|wish| wish.look(None)) {
            Some(Poll::Ready(Ok(loan))) => (self.wish, self.loan) = (None, Some(loan)),
            Some(Poll::Ready(Err(_))) => self.wish = None,
            Some(Poll::Pending) | None => {}
        }
        self.loan.take_if(|loan| loan.look(None).is_ready());
    }
}

/// How much of the stack was never used, in bytes.
fn stack_left() -> u32 {
    let end = END_OF_STACK.load(Relaxed);
    // SAFETY: all of it is memory.
    let is_free = |at: &usize| unsafe { end.add(*at).read_volatile() } == PAINT;
    (0..STACK).take_while(is_free).count() as u32 * 4
}

/// What a reader of doors says on its two wires, one bit each millisecond, with the pulls of the chip itself: the driver
/// leaves those alone. One bit may not come at all, and one may come on both wires at once.
fn show_card(value: u64, count: u32, without: Option<u32>, both: Option<u32>) {
    pull(true, true, Pupdr::PullUp);
    cpu::delay(64 * 100);
    for place in 0..count {
        // From the bit before, and not from the first: an emulator that was held up would put the late ones together.
        let before = Instant::now();
        while before.elapsed() < Duration::from_millis(1) {}
        let is_one = value >> ((count - 1 - place) % 64) & 1 == 1;
        let (zero, one) = if both == Some(place) { (true, true) } else { (!is_one, is_one) };
        if without != Some(place) {
            pull(zero, one, Pupdr::PullDown);
            cpu::delay(64 * 50);
            pull(zero, one, Pupdr::PullUp);
        }
    }
}

/// D0 is on A4, and D1 on A7.
fn pull(zero: bool, one: bool, to: Pupdr) {
    cortex_m::interrupt::free(|_| {
        pac::GPIOA.pupdr().modify(|w| {
            for (place, _) in [(4, zero), (7, one)].into_iter().filter(|(_, is_meant)| *is_meant) {
                w.set_pupdr(place, to);
            }
        });
    });
}
