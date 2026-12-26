// SPDX-License-Identifier: GPL-3.0-only

//! A whole device with a program at the other end of its cable, for scripts/console-test/run.py and
//! scripts/link-test/run.py, which are that computer in the emulator. The interface is the real one, with the areas that a
//! program needs to show what it can do. This is how the parts of `platform/link.rs` go together, as the firmware does not
//! start them yet.
//!
//! A computer can write to the card and delete from it, once the person said yes. While a finger holds Up, the card is
//! taken. It only fits when all of it is made as small as can be:
//!
//! ```sh
//! cargo firmware --example link_test --config 'profile.release.opt-level="z"'
//! ```

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    future::{Future, pending},
    mem::{self, MaybeUninit},
    pin::pin,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{End, Job, Needs, News, Runner, Why};
use oxiflipper_bluetooth::{Address, Name};
use oxiflipper_card::State;
use oxiflipper_design::{Key, Turn};
use oxiflipper_device::Move;
use oxiflipper_parts::{
    identity::{Identity, Panel},
    keys::{Contacts, Pace},
};
use oxiflipper_ports::Links;
use oxiflipper_second_core::{About, Me};
use oxiflipper_services::log::Level;
use oxiflipper_ui::{Ending, Language, Order, SdCard, Settings, Shell, Told, Work as _, oxi::ScreenSays};
use panic_probe as _;

mod device {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        files: Files = oxiflipper_area_files::Files;
        connection: Connection = oxiflipper_area_connection::Connection;
    }
}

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
use device::{Found, System, Work};
use light::Wish;
use platform::{
    cable::{self, Role, Users},
    condition,
    console::{Console, Memory},
    link::{Host, Sessions},
    roles::Roles,
};
use ports::{
    clock::Ticking,
    device::{Files, Own},
    files::{Desks, OwnDesk},
    links::Everybody,
    store::{self, Store},
};
use shared::Shared;

/// What each run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many bytes the console has, with all of its buffers.
    console: AtomicU32,
    /// The same of the sessions, and what they have in the arena.
    sessions: AtomicU32,
    in_arena: AtomicU32,
    /// The one on the display: 0 for none, 1 for whoever types and 2 for any other.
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

type Jobs = Runner<Order<Work>, Said, 4>;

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
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));

    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(platform::ending::run(store, keeper, shared)));
    let Desks { front, .. } = platform::card::start(tasks, keeper, &Ticking);
    let roles = roles(shared);

    let Programs { sessions, console, users } = programs(shared, identity, keeper, arena, store);
    tasks.spawn(defmt::unwrap!(run_sessions(sessions)));
    let usual: &dyn Role = console;
    tasks.spawn(defmt::unwrap!(cable::run(users, &shared.cable, arena, usual)));
    tasks.spawn(defmt::unwrap!(run_console(console)));

    let links: &Everybody<'static> =
        defmt::unwrap!(cortex_m::singleton!(: Everybody<'static> = Everybody::new(roles, sessions)));
    let jobs: &Jobs = defmt::unwrap!(cortex_m::singleton!(: Jobs = Jobs::new()));
    tasks.spawn(defmt::unwrap!(work(jobs, front, links)));
    tasks.spawn(defmt::unwrap!(hold_the_card(keeper)));
    let host: &mut Host<System> =
        defmt::unwrap!(cortex_m::singleton!(: Host<System> = Host::new(sessions, console, links)));
    let people = People { shell: shell(arena), host, jobs, sessions, console, arena, store, keeper, card: None };
    tasks.spawn(defmt::unwrap!(interface(display, identity.panel, shared, keys, people)));
}

struct Programs {
    sessions: &'static Sessions,
    console: &'static Console,
    users: &'static Users,
}

/// Apart from the first task, which would keep the room for all of it.
#[inline(never)]
fn programs(
    shared: &'static Shared,
    identity: &'static Identity,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
    store: &'static Store,
) -> Programs {
    let own: &Own = defmt::unwrap!(cortex_m::singleton!(: Own = Own::new(shared, identity, arena)));
    let files: &Files = defmt::unwrap!(cortex_m::singleton!(: Files = Files::new(keeper, identity)));
    let users: &Users = defmt::unwrap!(cortex_m::singleton!(: Users = Users::new()));
    let random = &shared.random;
    let free = arena.free();
    let parts = platform::link::Parts { own, files, random, store };
    // Whoever follows the events only has to see that the device was off since.
    let boot = Instant::now().as_ticks() as u32;
    let sessions: &Sessions =
        defmt::unwrap!(cortex_m::singleton!(: Sessions = defmt::unwrap!(Sessions::new(arena, parts, boot))));
    REPORT.in_arena.store((free - arena.free()) as u32, Relaxed);
    let memory = defmt::unwrap!(cortex_m::singleton!(: Memory = Memory::new()));
    let parts = platform::console::Parts { own, files, random, users, sessions, name: identity.name() };
    let console: &Console = defmt::unwrap!(cortex_m::singleton!(: Console = Console::new(memory, parts)));
    Programs { sessions, console, users }
}

#[inline(never)]
fn roles(shared: &'static Shared) -> &'static Roles {
    let about = About { software: Name::new("link-test"), protocol: Name::new("0.25") };
    let me = Me { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None };
    defmt::unwrap!(cortex_m::singleton!(: Roles = Roles::new(shared.bluetooth, &shared.random, about, me)))
}

/// With room for files it has 37 KB, so here it is in the arena, where no app needs that.
#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "what the arena gives is given once")]
fn shell(arena: &'static Arena) -> &'static mut Shell<System> {
    let block = defmt::unwrap!(arena.block(Layout::new::<Shell<System>>()));
    let place = block.start().cast::<MaybeUninit<Shell<System>>>();
    mem::forget(block);
    // SAFETY: the block is as large as this and lies as it has to, and it never goes back, so nobody else has it.
    let place = unsafe { &mut *place.as_ptr() };
    let shell = Shell::new_in(place, System::default, Settings::new(Language::English, Turn::Landscape));
    shell.start_up(millis(Instant::now()));
    shell
}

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

/// Does what the screens and the programs want, one job after the other.
#[embassy_executor::task]
async fn work(jobs: &'static Jobs, mut desk: OwnDesk, links: &'static dyn Links) {
    let held = defmt::unwrap!(cortex_m::singleton!(
        : oxiflipper_area_files::Held = oxiflipper_area_files::Held::default()
    ));
    loop {
        let (running, order) = jobs.next().await;
        REPORT.jobs.fetch_add(1, Relaxed);
        let ending = running.run(&Ticking, || async {
            let (tell, permit) = (running.tell::<Said>(), order.permit.as_ref());
            match &order.work {
                Work::Files(work) => {
                    let (card, stop, tell) = (desk.card(), running.stop(), &running.tell());
                    oxiflipper_area_files::Worker { card, clock: &Ticking, stop, tell }.run(work, held, permit).await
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
    shell: &'static mut Shell<System>,
    host: &'static mut Host<System>,
    jobs: &'static Jobs,
    sessions: &'static Sessions,
    console: &'static Console,
    arena: &'static Arena,
    store: &'static Store,
    keeper: &'static card::Keeper,
    /// What the shell knows of it.
    card: Option<SdCard>,
}

impl People {
    /// What there is to do after every key, every tick and everything that came.
    fn round(&mut self) {
        let Self { shell, host, jobs, .. } = self;
        shell.condition = Some(condition::now());
        let card = sd_card(self.keeper);
        if self.card.replace(card) != Some(card) {
            shell.sd_card(card);
        }
        let start = Instant::now();
        host.turn(shell, COLORS);
        REPORT.turn.fetch_max(start.elapsed().as_micros() as u32, Relaxed);
        if let Some(number) = jobs.front().filter(|number| !shell.wants(*number)) {
            jobs.stop(number, Why::Person);
        }
        if jobs.front().is_none()
            && let Some(order) = host.order(shell)
        {
            let (number, effect) = (order.number, order.work.effect());
            defmt::assert!(jobs.start(Job { number, effect, needs: Needs::NOTHING, work: order }).is_ok());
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
        match (is_down, key) {
            (true, Key::Back) => _ = self.host.back(self.shell),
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
        let question = u32::from(is_asking) * if typist.asks.is_some() { 1 } else { 2 };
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
    let mut display = defmt::unwrap!(display::Display::start(display, bus, panel).await);
    let (mut keys, mut contacts) = (keys::Keys::new(keys), Contacts::default());
    let (mut pace, mut wish, mut ending) = (Pace::default(), Wish::default(), None);
    let mut turn = pin!(bus.take());
    loop {
        people.round();
        let shell = &mut *people.shell;
        let new = Wish { color: shell.light(), is_display_lit: shell.is_lit() };
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        let started = shell.started();
        if let Some(pattern) = started {
            feedback::play(pattern);
        }
        let is_busy = wish != Wish::default() || started.is_some() || !contacts.is_at_rest();
        if !shell.is_due() {
            turn.set(bus.take());
        }
        let now = Instant::now();
        let next = Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into()));
        let happened = select3(
            only_if(shell.is_due(), turn.as_mut()),
            select3(only_if(contacts.is_at_rest(), keys.close()), next, people.sessions.changed()),
            select(people.jobs.news(), ports::device::moves()),
        );
        match happened.await {
            Either3::First(mine) => {
                if let Some(picture) = shell.picture() {
                    defmt::unwrap!(display.show(mine, picture));
                    people.host.drawn(shell);
                }
                turn.set(bus.take());
            }
            Either3::Third(Either::First((number, news))) => people.hear(number, news, &mut ending),
            Either3::Second(_) | Either3::Third(Either::Second(())) => {}
        }

        let now = Instant::now();
        let by_finger = contacts.read(keys.closed()).map(|(key, is_down)| Move { key, is_down });
        if let Some(touch) = by_finger {
            power::used();
            people.store.key_pressed();
            if touch.key == Key::Up {
                HOLDS.signal(touch.is_down);
            }
            people.touch(touch, now);
        } else if let Some(touch) = ports::device::next_move() {
            people.touch(touch, now);
        }
        people.shell.tick(millis(now));
    }
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
