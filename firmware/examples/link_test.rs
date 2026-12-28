// SPDX-License-Identifier: GPL-3.0-only

//! A whole device with a program at the other end of its cable, for scripts/console-test/run.py and
//! scripts/link-test/run.py, which are that computer in the emulator. The interface is the real one, with the areas that a
//! program needs to show what it can do. This is how the parts of `platform/link.rs` go together, as the firmware does not
//! start them yet.
//!
//! A computer can write to the card and delete from it, once the person said yes, and with `bt` it can have the radio of
//! the second core send. A package is only installed after another OK. No screen asks for that one yet, so here the next key
//! is the answer. In the emulator there is no air, and on a device there is. While a finger holds Up, the card is taken.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    alloc::Layout,
    future::{Future, pending, poll_fn},
    mem::{self, MaybeUninit},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{
    select::{Either, Either3, select, select3},
    yield_now,
};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{End, Job, Needs, News, Runner, Runners, Why};
use oxiflipper_archive::WINDOW;
use oxiflipper_bluetooth::{Address, Name, information};
use oxiflipper_card::State;
use oxiflipper_design::{Key, Turn};
use oxiflipper_device::Move;
use oxiflipper_operations::{Calls, Host as Lends, Unpacking};
use oxiflipper_packages::Own as Chosens;
use oxiflipper_parts::{
    identity::{Identity, Panel},
    keys::{BOUNCE, Contacts},
};
use oxiflipper_ports::{Antenna, Chosen, Desk, Limits, Links, Permit, Pool};
use oxiflipper_second_core::{About, Me, Shelf};
use oxiflipper_services::log::Level;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    self as ui, Area, Door, Ending, Language, NotHere, Order, PartId, SdCard, Settings, Shell, Stays, Told, Work as _,
    oxi::{ProblemCode, ScreenSays},
};
use oxiflipper_updating::Reader;
use panic_probe as _;

mod device {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        files: Files = oxiflipper_area_files::Files;
        connection: Connection = oxiflipper_area_connection::Connection;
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
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
    pub mod card;
    pub mod commands;
    pub mod condition;
    pub mod console;
    pub mod ending;
    pub mod factory_keys;
    pub mod guise;
    pub mod link;
    pub mod plug;
    pub mod region;
    pub mod roles;
    pub mod rooms;
    pub mod trash;
}
#[path = "../src/ports"]
mod ports {
    pub mod antenna;
    pub mod app_air;
    pub mod battery;
    pub mod built;
    pub mod buzzer;
    pub mod clock;
    pub mod codes;
    pub mod coil;
    pub mod contact;
    pub mod device;
    pub mod ear;
    pub mod emitter;
    pub mod files;
    pub mod key_pins;
    pub mod links;
    pub mod machine;
    pub mod makers;
    pub mod near;
    pub mod offer;
    pub mod pins;
    pub mod power;
    pub mod radio;
    pub mod random;
    pub mod store;
    pub mod tester;
    pub mod update;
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
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
mod watch;

mod made {
    #![allow(dead_code, reason = "nothing here opens a part")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use arena::Arena;
use board::Board;
use device::{Found, System, Work};
use kept::Kept;
use light::Wish;
use platform::{
    cable::{self, Role, Users},
    condition,
    console::{Console, Doors, Memory},
    link::{Host, Sessions},
    plug,
    region::Country,
    roles::Roles,
};
use ports::{
    app_air::Choices,
    clock::Ticking,
    device::{Files, Own},
    emitter::Lamp,
    files::{Desks, OwnDesk},
    links::Everybody,
    machine::{self, Machine},
    offer::Offer,
    store::{self, Store},
    tester::Tester,
    update::Updates,
};
use radios::outside::Select;
use rooms::{Rooms, Shelves};
use shared::Shared;

type App = System<InProgram>;

/// What each run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many bytes the console has, with all of its buffers.
    console: AtomicU32,
    /// The same of the sessions, and what they have in the arena.
    sessions: AtomicU32,
    in_arena: AtomicU32,
    /// The one on the display: 0 for none, 1 for whoever types, 2 for any other and 3 for a package.
    question: AtomicU32,
    /// Somebody acts, and Back stops them.
    acting: AtomicU32,
    /// Keys that went down.
    presses: AtomicU32,
    /// One bit for each key that is down.
    down: AtomicU32,
    /// Somebody has the card for as long as a finger holds Up.
    has_card: AtomicU32,
    /// The longest that a turn of the programs took, in microseconds.
    turn: AtomicU32,
    /// The jobs that began.
    jobs: AtomicU32,
    /// What is free in the arena.
    free: AtomicU32,
    is_locked: AtomicU32,
    /// For how long the device is on, in milliseconds.
    now: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi link test  1",
    console: AtomicU32::new((size_of::<Memory>() + size_of::<Console>()) as u32),
    sessions: AtomicU32::new(size_of::<Sessions>() as u32),
    in_arena: AtomicU32::new(0),
    question: AtomicU32::new(0),
    acting: AtomicU32::new(0),
    presses: AtomicU32::new(0),
    down: AtomicU32::new(0),
    has_card: AtomicU32::new(0),
    turn: AtomicU32::new(0),
    jobs: AtomicU32::new(0),
    free: AtomicU32::new(0),
    is_locked: AtomicU32::new(0),
    now: AtomicU32::new(0),
};

/// For as long as a contact bounces, in the time of the tasks.
const SETTLES: Duration = Duration::from_millis(BOUNCE as u64);
/// The scripts wait by the clock in the report, so it goes on also when nothing else does.
const REPORTS: Duration = Duration::from_millis(100);

/// The colors of the display with its light on, for whoever mirrors it.
const COLORS: (u32, u32) = (0x00FF_8C29, 0x001B_120C);

/// What a job tells: what it found, and then how it ended.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put it in")]
enum Said {
    Found(Found),
    Over(Ending),
}

impl From<oxiflipper_area_files::Found> for Said {
    fn from(found: oxiflipper_area_files::Found) -> Self {
        Self::Found(Found::Files(found))
    }
}

/// With the part of its area whose code does it.
type Jobs = Runner<(Order<Work>, u8), Said, 4>;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
/// A finger went onto Up, or left it.
static HOLDS: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

// The memory of the tasks is not where `cortex-m-rt` looks for what begins as zeros: see build.rs. It calls this first.
core::arch::global_asm!(
    ".section .text.__pre_init, \"ax\", %progbits",
    ".global __pre_init",
    ".type __pre_init, %function",
    ".thumb_func",
    "__pre_init:",
    "movs r2, #0",
    "ldr r0, =_programs_start",
    "ldr r1, =_programs_end",
    "0:",
    "cmp r0, r1",
    "beq 1f",
    "stm r0!, {{r2}}",
    "b 0b",
    "1:",
    "ldr r0, =_tasks_start",
    "ldr r1, =_tasks_end",
    "2:",
    "cmp r0, r1",
    "beq 3f",
    "stm r0!, {{r2}}",
    "b 2b",
    "3:",
    "bx lr",
    ".pool",
    ".size __pre_init, . - __pre_init",
    ".text",
);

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
    card: board::Card,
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
    Parts { shared, identity, card: board.card, display: board.display, keys: board.keys, mailbox: board.mailbox }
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

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, identity, card, display, keys, mailbox } = parts;
    let keeper = keeper(card, shared);
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));

    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(platform::ending::run(store, keeper, shared)));
    let Desks { front, asked, typed, .. } = platform::card::start(tasks, keeper, &Ticking);
    let roles = roles(shared);
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));
    tasks.spawn(defmt::unwrap!(own(roles, store)));
    let machine: &Machine = defmt::unwrap!(cortex_m::singleton!(
        : Machine = Machine::new(*identity, store, keeper, shared.bluetooth, arena, shared)
    ));
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    let updates: &Updates = defmt::unwrap!(cortex_m::singleton!(
        : Updates = Updates::new(machine, Chosens { store, chosen: &Settled }, arena, &[])
    ));
    let offer: &Offer = defmt::unwrap!(cortex_m::singleton!(: Offer = Offer::new()));

    let own: &Own = defmt::unwrap!(cortex_m::singleton!(: Own = Own::new(shared, identity, arena)));
    let unpacking: &Unpacking = defmt::unwrap!(cortex_m::singleton!(: Unpacking = Unpacking::new()));
    let files: &Files = defmt::unwrap!(cortex_m::singleton!(: Files = Files::new(keeper, identity, unpacking)));
    let shelves = Shelves::start(arena, &made::MANIFEST);
    tasks.spawn(defmt::unwrap!(platform::rooms::run(shelves, keeper)));
    let calls: &Calls = defmt::unwrap!(cortex_m::singleton!(: Calls = Calls::new()));
    let code = platform::commands::Code { calls, shelves, arena, keeper };
    let random: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(ports::random::run(random, &shared.random)));
    let country: &Country = defmt::unwrap!(cortex_m::singleton!(: Country = Country::new(identity.region)));
    let drivers = platform::commands::Drivers {
        shared,
        store,
        desk: typed,
        random,
        tester: Tester::new(roles),
        identity,
        law: country.law(),
        updates,
        offer,
        choices: &|| Choices {
            antenna: Antenna::Inside,
            module: Select::Pin4 { has_amplifier: false },
            lamp: Lamp::Inside,
            limits: Limits::Region,
        },
    };
    tasks.spawn(defmt::unwrap!(platform::commands::run(code, drivers)));
    tasks.spawn(defmt::unwrap!(platform::commands::keep_pins(calls, shared)));
    tasks.spawn(defmt::unwrap!(platform::commands::take_apart(code, unpacking, asked)));
    let doors = Doors { own, files, offer, calls };
    let Programs { sessions, console } = programs(doors, shared, arena, store);
    let users: &Users = defmt::unwrap!(cortex_m::singleton!(: Users = Users::new()));
    tasks.spawn(defmt::unwrap!(plug::run(users)));
    tasks.spawn(defmt::unwrap!(run_sessions(sessions)));
    let usual: &dyn Role = console;
    tasks.spawn(defmt::unwrap!(cable::run(users, &shared.cable, arena, usual)));
    tasks.spawn(defmt::unwrap!(run_console(console)));

    let links: &Everybody<'static> =
        defmt::unwrap!(cortex_m::singleton!(: Everybody<'static> = Everybody::new(roles, sessions)));
    let jobs: &Jobs = defmt::unwrap!(cortex_m::singleton!(: Jobs = Jobs::new()));
    tasks.spawn(defmt::unwrap!(work(jobs, front, links, arena)));
    tasks.spawn(defmt::unwrap!(hold_the_card(keeper)));
    let host: &mut Host<App> = defmt::unwrap!(
        cortex_m::singleton!(: Host<App> = Host::new(sessions, console, links, &oxiflipper_area_home::ALARM))
    );
    let people = People {
        shell: shell(arena, shelves),
        lends: lends(calls),
        host,
        jobs,
        sessions,
        console,
        offer,
        taken: None,
        arena,
        store,
        keeper,
        card: None,
    };
    tasks.spawn(defmt::unwrap!(interface(display, identity.panel, shared, keys, people)));
}

struct Programs {
    sessions: &'static Sessions,
    console: &'static Console,
}

/// Apart from the first task, which would keep the room for all of it.
#[inline(never)]
fn programs(doors: Doors, shared: &'static Shared, arena: &'static Arena, store: &'static Store) -> Programs {
    let free = arena.free();
    let parts = platform::link::Parts { own: doors.own, files: doors.files, random: &shared.random, store };
    // Whoever follows the events only has to see that the device was off since.
    let boot = Instant::now().as_ticks() as u32;
    let sessions: &Sessions =
        defmt::unwrap!(cortex_m::singleton!(: Sessions = defmt::unwrap!(Sessions::new(arena, parts, boot))));
    REPORT.in_arena.store((free - arena.free()) as u32, Relaxed);
    let memory = defmt::unwrap!(cortex_m::singleton!(: Memory = Memory::new()));
    let console: &Console = defmt::unwrap!(cortex_m::singleton!(: Console = Console::new(memory, doors, sessions)));
    Programs { sessions, console }
}

#[inline(never)]
fn roles(shared: &'static Shared) -> &'static Roles {
    let about = About {
        software: information::software_revision("0123abcd", "link-test", "1", "25-12-2026"),
        protocol: Name::new("0.25"),
    };
    let me = Me { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None };
    defmt::unwrap!(cortex_m::singleton!(: Roles = Roles::new(shared.bluetooth, &shared.random, about, me)))
}

/// No job of the screens has a radio here.
fn lends(calls: &'static Calls) -> Lends<'static, (), (), 1, 1> {
    let runners = defmt::unwrap!(cortex_m::singleton!(: Runners<(), (), 1, 1> = Runners::new()));
    Lends::new(&calls.turns, runners)
}

/// In the arena, where no app needs the room.
#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "what the arena gives is given once")]
fn shell(arena: &'static Arena, shelves: &'static Shelves) -> &'static mut Shell<App> {
    let block = defmt::unwrap!(arena.block(Layout::new::<Shell<App>>()));
    let place = block.start().cast::<MaybeUninit<Shell<App>>>();
    mem::forget(block);
    // SAFETY: the block is as large as this and lies as it has to, and it never goes back, so nobody else has it.
    let place = unsafe { &mut *place.as_ptr() };
    let shell =
        Shell::new_in(place, || App::new(InProgram(Rooms(shelves))), Settings::new(Language::English, Turn::Landscape));
    shell.start_up(millis(Instant::now()));
    shell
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

/// OK was pressed for the package.
struct Pressed;
impl Permit for Pressed {}

#[embassy_executor::task]
async fn run_sessions(sessions: &'static Sessions) {
    sessions.run().await
}

#[embassy_executor::task]
async fn run_console(console: &'static Console) {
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

/// The memory of the device, with the code of every area in the program: the card of this trial has no parts.
struct InProgram(Rooms);

type Place<T> = <Rooms as ui::Memory>::Place<T>;
type Away<T> = <Rooms as ui::Memory>::Away<T>;

impl ui::Memory for InProgram {
    type Place<T: Stays> = Place<T>;
    type Away<T: Stays> = Away<T>;
    type Code<A: Area> = &'static dyn Door<A>;
    type Extra<T: Stays + Default> = ui::Own<T>;

    fn place<T: Stays + Default>(&mut self) -> Result<Place<T>, NotHere> {
        self.0.place()
    }

    fn first<T: Stays + Default>(&mut self) -> Place<T> {
        self.0.first()
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<&'static dyn Door<A>, NotHere> {
        Ok(A::code(part.part))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Place<T>,
        held: Place<U>,
    ) -> Result<(Away<T>, Away<U>), (Place<T>, Place<U>)> {
        self.0.put_away(room, held)
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Away<T>,
        held: Away<U>,
    ) -> Result<(Place<T>, Place<U>), ((Away<T>, Away<U>), NotHere)> {
        self.0.bring_back(room, held)
    }
}

/// Does what the screens and the programs want, one job after the other.
#[embassy_executor::task]
async fn work(jobs: &'static Jobs, mut desk: OwnDesk, links: &'static dyn Links, arena: &'static Arena) {
    let held = defmt::unwrap!(cortex_m::singleton!(
        : oxiflipper_area_files::Held = oxiflipper_area_files::Held::default()
    ));
    loop {
        let (running, (order, part)) = jobs.next().await;
        REPORT.jobs.fetch_add(1, Relaxed);
        let ending = running.run(&Ticking, || async {
            let (tell, permit) = (running.tell::<Said>(), order.permit.as_ref());
            match &order.work {
                Work::Files(work) => {
                    let (card, stop, tell) = (desk.card(), running.stop(), &running.tell());
                    let worker = oxiflipper_area_files::Worker { card, images: None, clock: &Ticking, stop, tell };
                    match part {
                        0 => worker.look(work, held).await,
                        1 => worker.run_errand(work, held, permit).await,
                        2 => worker.run_job(work, permit).await,
                        // It is as large as the window of a packed archive.
                        _ => match Kept::new(arena, || [0; WINDOW]) {
                            Some(mut window) => worker.run_unpacking(work, permit, &mut window).await,
                            None => Ending::Failed(ProblemCode::Busy),
                        },
                    }
                }
                Work::Connection(work) => {
                    let permit = permit.map(|permit| permit as _);
                    let found = async |found| tell.fact(Said::Found(Found::Connection(found))).await;
                    oxiflipper_area_connection::work(work, permit, links, &Ticking, found).await
                }
                // There is nothing of the person here that the first screen could show.
                Work::Home(oxiflipper_area_home::Work::Things) => {
                    tell.fact(Said::Found(Found::Home(oxiflipper_area_home::Found::Things(true)))).await;
                    Ending::Done
                }
                Work::Home(_) => {
                    tell.fact(Said::Found(Found::Home(oxiflipper_area_home::Found::Count(0)))).await;
                    Ending::Done
                }
            }
        });
        if let Some(ending) = ending.await {
            running.tell().fact(Said::Over(ending)).await;
        }
    }
}

struct People {
    shell: &'static mut Shell<App>,
    /// The radios, for the commands of the cable.
    lends: Lends<'static, (), (), 1, 1>,
    host: &'static mut Host<App>,
    jobs: &'static Jobs,
    sessions: &'static Sessions,
    console: &'static Console,
    offer: &'static Offer,
    /// This key was for the package, and the shell does not hear of it.
    taken: Option<Key>,
    arena: &'static Arena,
    store: &'static Store,
    keeper: &'static card::Keeper,
    /// What the shell knows of it.
    card: Option<SdCard>,
}

impl People {
    /// What there is to do after every key, every tick and everything that came.
    fn round(&mut self) {
        let Self { shell, host, jobs, lends, .. } = self;
        shell.condition = Some(condition::now(&shell.settings.clock));
        let card = sd_card(self.keeper);
        if self.card.replace(card) != Some(card) {
            shell.sd_card(card);
        }
        let start = Instant::now();
        lends.look(shell);
        host.turn(shell, COLORS);
        REPORT.turn.fetch_max(start.elapsed().as_micros() as u32, Relaxed);
        if let Some(number) = jobs.front().filter(|number| !shell.wants(*number)) {
            jobs.stop(number, Why::Person);
        }
        if jobs.front().is_none()
            && let Some(order) = host.order(shell)
        {
            let (number, part) = (order.number, order.work.part.part);
            match shell.whole(order) {
                Some(order) => {
                    let effect = order.work.effect();
                    defmt::assert!(
                        jobs.start(Job { number, effect, needs: Needs::NOTHING, work: (order, part) }).is_ok()
                    );
                }
                None => host.tell(number, Told::Over(Ending::Stopped), shell),
            }
        }
        self.report();
    }

    fn hear(&mut self, number: u32, news: News<Said>, ending: &mut Option<Ending>) {
        let told = match news {
            News::Fact(Said::Found(found)) => Told::Found(found),
            News::Fact(Said::Over(how)) => {
                *ending = Some(how);
                return;
            }
            News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
            News::Ended(End { .. }) => Told::Over(ending.take().unwrap_or(Ending::Stopped)),
        };
        self.host.tell(number, told, self.shell);
    }

    fn touch(&mut self, Move { key, is_down }: Move, now: Instant) {
        if is_down {
            REPORT.presses.fetch_add(1, Relaxed);
            log::say!(Level::Info, "screen", "{key:?} went down");
        }
        if is_down && self.offer.is_shown() {
            self.taken = Some(key);
            match key {
                Key::Ok => self.offer.agree(&Pressed, Reader::default()),
                _ => self.offer.refuse(),
            }
        }
        match (is_down, key) {
            _ if self.taken == Some(key) => self.taken = self.taken.filter(|_| is_down),
            (true, Key::Back) => _ = self.host.back(self.shell, now),
            (true, key) => self.shell.down(key, millis(now)),
            (false, key) => self.shell.up(key, millis(now)),
        }
        let bit = 1 << key as u32;
        if is_down {
            REPORT.down.fetch_or(bit, Relaxed)
        } else {
            REPORT.down.fetch_and(!bit, Relaxed)
        };
        ports::device::moved(Move { key, is_down });
    }

    fn report(&mut self) {
        let typist = self.console.typist();
        let is_asking = self.shell.look(0).lend(|screen| screen.says == ScreenSays::Asking);
        let question = match () {
            () if self.offer.is_shown() => 3,
            () if !is_asking => 0,
            () if typist.asks.is_some() => 1,
            () => 2,
        };
        REPORT.question.store(question, Relaxed);
        REPORT.acting.store((typist.acts || self.sessions.acting().is_some()).into(), Relaxed);
        REPORT.free.store(self.arena.free() as u32, Relaxed);
        REPORT.is_locked.store(self.shell.is_locked().into(), Relaxed);
        REPORT.now.store(millis(Instant::now()), Relaxed);
    }
}

fn sd_card(keeper: &card::Keeper) -> SdCard {
    match keeper.state() {
        State::Ready { .. } => SdCard::Ready { serial: 1, has_trash: false },
        State::Starting | State::Formatting => SdCard::Reading,
        State::Empty | State::Released | State::Unread { .. } => SdCard::Missing,
    }
}

/// As `interface.rs`, with the programs.
#[embassy_executor::task]
async fn interface(
    display: display::Wires,
    panel: Panel,
    shared: &'static Shared,
    keys: keys::Wires,
    mut people: People,
) {
    let bus = &shared.display_and_card;
    display::start(display, bus, panel);
    let (mut keys, mut contacts) = (keys::Keys::new(keys), Contacts::default());
    let (mut wish, mut ending) = (Wish::default(), None);
    yield_now().await;
    // When the shell was told the time, and when somebody looked at the contacts.
    let mut now = Instant::now();
    let mut looked = now;
    loop {
        people.round();
        let shell = &mut *people.shell;
        let new = Wish::of(shell.says_now(), shell.is_lit());
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        if let Some(pattern) = shell.started() {
            feedback::play(pattern);
        }
        let rests = Duration::from_millis(shell.rests_for().into()).min(REPORTS);
        let next = now + if shell.is_due() { SETTLES } else { rests };
        let next = Timer::at(if contacts.is_at_rest() { next } else { next.min(looked + SETTLES) });
        let happened = select3(
            only_if(shell.is_due(), display::is_free()),
            select3(
                only_if(contacts.is_at_rest(), keys.close()),
                next,
                select(people.sessions.changed(), poll_fn(|cx| people.lends.poll_called(cx))),
            ),
            select(people.jobs.news(), ports::device::moves()),
        );
        match happened.await {
            Either3::First(()) => {
                if let Some(picture) = shell.picture() {
                    display::show(picture).await;
                    people.host.drawn(shell);
                }
            }
            Either3::Third(Either::First((number, news))) => people.hear(number, news, &mut ending),
            Either3::Second(_) | Either3::Third(Either::Second(())) => {}
        }

        now = Instant::now();
        let mut by_finger = None;
        if contacts.is_at_rest() || now >= looked + SETTLES {
            looked = now;
            by_finger = contacts.read(keys.closed()).map(|(key, is_down)| Move { key, is_down });
        }
        if let Some(touch) = by_finger {
            power::used(now);
            people.store.key_pressed();
            if touch.key == Key::Up {
                HOLDS.signal(touch.is_down);
            }
            people.touch(touch, now);
        } else if let Some(touch) = ports::device::next_move() {
            people.touch(touch, now);
        }
        people.shell.tick(millis(now));
        people.host.ringer().tick(people.shell, calendar::now());
    }
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
