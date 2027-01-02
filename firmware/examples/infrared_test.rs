// SPDX-License-Identifier: GPL-3.0-only

//! The jobs of the infrared area over the drivers of the device, begun by the shell as the person gets there with the keys.
//! The files are those of the card. scripts/infrared-test/run.py runs it in the emulator: it presses the keys, reads what the
//! screen says, plays remotes to the receiver, and says whether what the light sent is what the area says that it sends.
//!
//! It sends nothing by itself. Three pins of the header are for the trial, while they are high: with pin 7 another job takes
//! pin 2, with pin 6 whatever goes on is dropped where it is, and with pin 5 the charger says that too much is drawn from the
//! 5 V, which the emulator's cannot.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    cell::RefCell,
    fmt::{self, Write as _},
    future::Future,
    mem::{self, MaybeUninit, size_of},
    ptr,
    sync::atomic::{AtomicPtr, AtomicU8, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt, pac};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job, Needs, News, Runner, Tell, Why};
use oxiflipper_card::Seen;
use oxiflipper_design::Key;
use oxiflipper_header::{Seen as Charger, State};
use oxiflipper_parts::{
    identity::Panel,
    keys::{BOUNCE, Contacts},
};
use oxiflipper_ports::{
    Files as Card, Pin, Pins as _, Pull,
    mods::{self, Mods},
};
use oxiflipper_ui::{
    Ending, Order, Place, SdCard, Settings, Shell, Told, Work as _,
    oxi::{Effect, ProblemCode, ScreenContent},
    settings::{LockAfter, StaysLit},
};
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
#[path = "../src/jobs"]
mod jobs {
    pub mod files;
    pub mod infrared;
}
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
    pub mod card;
    pub mod condition;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    pub mod ear;
    pub mod emitter;
    pub mod files;
    pub mod pins;
    pub mod power;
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
use board::Board;
use header::{
    five_volts,
    owner::{Ask, Parts as Wanted},
};
use in_flash::{InFlash, in_flash};
use keys::Keys;
use ports::{clock::Ticking, files::OwnDesk, pins::Kept};
use shared::Shared;
use signals::Rings;

/// The areas that a person goes through on the way to a remote. In the catalog the infrared one is only begun, so it is not
/// on the device, and the firmware has no task for its jobs.
mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        infrared: Infrared = oxiflipper_area_infrared::Infrared;
        files: Files = oxiflipper_area_files::Files;
    }
}

use slips::{Found, Work};

type System = areas::System<InFlash>;
type Held = rooms::Erased<()>;

const TEXT: usize = 1024;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Since the start, by the clock of the firmware.
    millis: AtomicU32,
    pictures: AtomicU32,
    /// How many jobs began, and how many are over.
    began: AtomicU32,
    over: AtomicU32,
    /// How the last one ended: 1 by itself, 2 because somebody stopped it, 3 with a problem, and 4 was dropped.
    ending: AtomicU32,
    /// How many of them left something on, and what the last of these left.
    restless: AtomicU32,
    left_on: AtomicU32,
    /// By the same clock: when Back went down, or something came from outside, and when the last job was at rest.
    asked: AtomicU32,
    rested: AtomicU32,
    /// Whether another job has pin 2, and whether somebody wants the 5 V.
    has_other: AtomicU32,
    has_power: AtomicU32,
    /// In bytes: the largest future of a job with its drivers, and what nobody ever used of the stack.
    future: AtomicU32,
    stack_left: AtomicU32,
    /// The same as `began`, but read before the text.
    is_written: AtomicU32,
    length: AtomicU32,
    /// The name of the screen, its title, and its rows or lines.
    text: [AtomicU8; TEXT],
    is_begun: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi infrared 01\0",
    millis: AtomicU32::new(0),
    pictures: AtomicU32::new(0),
    began: AtomicU32::new(0),
    over: AtomicU32::new(0),
    ending: AtomicU32::new(0),
    restless: AtomicU32::new(0),
    left_on: AtomicU32::new(0),
    asked: AtomicU32::new(0),
    rested: AtomicU32::new(0),
    has_other: AtomicU32::new(0),
    has_power: AtomicU32::new(0),
    future: AtomicU32::new(0),
    stack_left: AtomicU32::new(0),
    is_written: AtomicU32::new(0),
    length: AtomicU32::new(0),
    text: [const { AtomicU8::new(0) }; TEXT],
    is_begun: AtomicU32::new(0),
};

/// The jobs of the screen. How a job ended goes beside its news, which only say whether it did.
static ENDING: Signal<CriticalSectionRawMutex, Option<Ending>> = Signal::new();
static DROP: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static OTHER: Signal<CriticalSectionRawMutex, bool> = Signal::new();

/// A work, and what its area keeps for it. The first screen keeps nothing.
type Doing = (Order<Work>, Option<Held>);

struct Jobs {
    runner: Runner<Doing, Found, 2>,
    /// What the last one had of its area, until the shell has it again.
    back: RefCell<Option<(Place, Held)>>,
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// In words. What is always there leaves less beside it than all of this at once needs, so it is in the arena.
const STACK: usize = 8 * 1024;
// So the other one only has to do until then: see build.rs.
core::arch::global_asm!(".global _least_stack", ".set _least_stack, 0");
/// What it is filled with at the start.
const PAINT: u32 = 0xcccc_cccc;

static END_OF_STACK: AtomicPtr<u32> = AtomicPtr::new(ptr::null_mut());
static ARENA: AtomicPtr<Arena> = AtomicPtr::new(ptr::null_mut());

#[cortex_m_rt::entry]
fn main() -> ! {
    let arena: &'static mut Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    ARENA.store(arena, Relaxed);
    let end = place::<[u64; STACK / 2]>(the_arena()).as_mut_ptr().cast::<u32>();
    END_OF_STACK.store(end, Relaxed);
    // SAFETY: the block is only for this, and nobody comes back to what is on the stack until now.
    unsafe {
        (0..STACK).for_each(|at| end.add(at).write_volatile(PAINT));
        asm::bootstrap(end.add(STACK), go as *const u32)
    }
}

fn the_arena() -> &'static Arena {
    // SAFETY: `main` puts it there before anything else, for good, and nobody changes it by itself.
    defmt::unwrap!(unsafe { ARENA.load(Relaxed).as_ref() })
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

extern "C" fn go() -> ! {
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    radios::rest(&mut *defmt::unwrap!(shared.bench.try_take()));
    let parts =
        Parts { shared, card: board.card, display: board.display, panel: board.identity.panel, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, display, panel, keys } = parts;
    let keeper = card_keeper(card, shared);
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, .. } = platform::card::start(tasks, keeper, &Ticking);
    let arena = the_arena();
    arena.share();
    let jobs: &Jobs =
        defmt::unwrap!(cortex_m::singleton!(: Jobs = Jobs { runner: Runner::new(), back: RefCell::new(None) }));
    tasks.spawn(defmt::unwrap!(work(jobs, shared, front, keeper, arena)));
    tasks.spawn(defmt::unwrap!(another()));
    tasks.spawn(defmt::unwrap!(outside()));
    tasks.spawn(defmt::unwrap!(interface(jobs, arena, keeper, shared, display, panel, keys)));
}

/// The task that has the drivers.
#[embassy_executor::task]
async fn work(
    jobs: &'static Jobs,
    shared: &'static Shared,
    mut desk: OwnDesk,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
) {
    let memory = cortex_m::singleton!(
        : [[AtomicU32; jobs::infrared::PLACES]; 2] = [const { [const { AtomicU32::new(0) }; jobs::infrared::PLACES] }; 2]
    );
    let mut rings = Rings::new(defmt::unwrap!(memory));
    loop {
        let (running, (Order { work: given, permit, place, .. }, mut held)) = jobs.runner.next().await;
        DROP.reset();
        let (stop, clock) = (running.stop(), &Ticking);
        let part = given.part().map_or(0, |part| part.part);
        let ending = match (
            given.look::<oxiflipper_area_infrared::Infrared>(),
            given.look::<oxiflipper_area_files::Files>(),
            given.look::<oxiflipper_area_home::Home>(),
        ) {
            (Some(work), ..) => {
                let held =
                    defmt::unwrap!(held.as_mut().and_then(|held| held.held::<oxiflipper_area_infrared::Infrared>()));
                let telling = given.telling::<oxiflipper_area_infrared::Infrared>(running.tell());
                let tell = Tell::new(&telling);
                let lent = jobs::infrared::Lent { shared, rings: &mut rings, files: Card::new(desk.card()), held };
                let job = || weighed(jobs::infrared::work(part, work, permit.as_ref(), lent, stop, &tell));
                match select(running.run(clock, job), DROP.wait()).await {
                    Either::First(ending) => ending,
                    Either::Second(()) => None,
                }
            }
            (_, Some(work), _) => {
                let held = defmt::unwrap!(held.as_mut().and_then(|held| held.held::<oxiflipper_area_files::Files>()));
                let telling = given.telling::<oxiflipper_area_files::Files>(running.tell());
                let tell = Tell::new(&telling);
                let card = desk.card();
                running
                    .run(clock, || {
                        jobs::files::work(part, work, permit.as_ref(), card, keeper, arena, held, stop, &tell)
                    })
                    .await
            }
            (_, _, Some(work)) => {
                let telling = given.telling::<oxiflipper_area_home::Home>(running.tell());
                let tell = Tell::new(&telling);
                let mut found = heapless::Vec::<_, 8>::new();
                let mut files = Card::new(desk.card());
                let is_there = |_: &str| true;
                let done = running
                    .run(clock, || async {
                        let see = &mut |new| _ = found.push(new);
                        oxiflipper_area_home::run(&mut files, &mut Mods::new(&NoMods), work, &is_there, see).await
                    })
                    .await;
                for found in found {
                    tell.fact(found).await;
                }
                done.map(|done| done.map_or_else(Ending::Failed, |()| Ending::Done))
            }
            _ => defmt::unreachable!("it is of another area"),
        };
        *jobs.back.borrow_mut() = held.map(|held| (place, held));
        ENDING.signal(ending);
        note_rest();
        drop(running);
    }
}

/// There are no apps on this card.
struct NoMods;

impl mods::Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut mods::Ask<'_>) -> Poll<Result<mods::Answer, mods::Trouble>> {
        Poll::Ready(Err(mods::Trouble::NotFound))
    }

    fn give_up(&self) {}
}

fn weighed<F: Future>(future: F) -> F {
    REPORT.future.fetch_max(size_of::<F>() as u32, Relaxed);
    future
}

/// Pins, timers and channels, which all have to be as if nobody had used them, but for the pin that another job took.
fn note_rest() {
    REPORT.rested.store(millis(Instant::now()), Relaxed);
    use pac::gpio::vals::{Moder, Odr};
    let dma = pac::DMA2;
    let light = pac::GPIOB;
    let is_dark = light.moder().read().moder(9) == Moder::Output && light.odr().read().odr(9) == Odr::Low;
    let is_let_go = REPORT.has_other.load(Relaxed) != 0
        || matches!(pac::GPIOA.moder().read().moder(7), Moder::Analog | Moder::Input);
    let left_on = [
        (0..2).any(|channel| dma.ch(channel).cr().read().en()),
        pac::RCC.apb2enr().read().tim1en(),
        pac::RCC.apb1enr1().read().tim2en(),
        !is_dark,
        !is_let_go,
    ];
    let left_on = left_on.into_iter().rev().fold(0, |all, is_on| all << 1 | u32::from(is_on));
    if left_on != 0 {
        REPORT.restless.fetch_add(1, Relaxed);
        REPORT.left_on.store(left_on, Relaxed);
    }
}

/// What happens to a job, by the pins of the trial: somebody else wants its pin, it is dropped, the charger says that the
/// module takes too much, and no task gets its turn for a while.
#[embassy_executor::task]
async fn outside() {
    let kept = Kept::new("Trial", None);
    let mut pins = &kept;
    let wires = [Pin::C3, Pin::B2, Pin::B3, Pin::A4];
    defmt::unwrap!(pins.take(wires.iter().fold(0, |all, pin| all | pin.bit()), false).ok());
    wires.iter().for_each(|pin| pins.listen(*pin, Pull::Down));
    let watch = async {
        let mut were = [false; 4];
        loop {
            Timer::after_millis(1).await;
            let are = wires.map(|pin| pins.is_high(pin));
            if are != were {
                REPORT.asked.store(millis(Instant::now()), Relaxed);
            }
            if are[0] != were[0] {
                OTHER.signal(are[0]);
            }
            if are[1] && !were[1] {
                DROP.signal(());
            }
            if are[2] && !were[2] {
                let seen = Charger { feeds: false, has_cable: false, has_fault: true, millivolts: 3_900 };
                five_volts::look(Some(seen), None);
                five_volts::look(Some(Charger { has_fault: false, ..seen }), None);
            }
            if are[3] && !were[3] {
                asm::delay(BUSY);
            }
            were = are;
        }
    };
    select(watch, kept.keep()).await;
}

/// In rounds of two instructions, which are beats of the clock in the emulator: 150 ms, three times as long as the light can
/// go on by itself.
const BUSY: u32 = 150 * 64_000 / 2;

/// Somebody else who has pin 2 for a while, and takes it from whoever has it.
#[embassy_executor::task]
async fn another() {
    loop {
        while !OTHER.wait().await {}
        let ask = Ask::new("Logger", Wanted::pin(oxiflipper_header::Pin::A7)).taking_over(true);
        let loan = defmt::unwrap!(defmt::unwrap!(ask.lend().ok()).await.ok());
        REPORT.has_other.store(1, Relaxed);
        while OTHER.wait().await {}
        drop(loan);
        REPORT.has_other.store(0, Relaxed);
    }
}

/// After so long without news of a work, the next one goes on already.
const SETTLED: embassy_time::Duration = embassy_time::Duration::from_millis(50);

/// The loop of `interface.rs`, with somebody who does the works.
#[embassy_executor::task]
async fn interface(
    jobs: &'static Jobs,
    arena: &'static Arena,
    keeper: &'static card::Keeper,
    shared: &'static Shared,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
) {
    display::start(display, &shared.display_and_card, panel);
    let (keys, mut contacts) = (Keys::new(keys), Contacts::default());
    let mut listener = keeper.listen();
    let shell = shell(arena);
    let mut now = Instant::now();
    shell.start_up(millis(now));
    let mut number = 0;
    let (mut heard, mut is_written) = (now, true);
    loop {
        if shell.is_due()
            && let Some(picture) = shell.picture()
        {
            display::show(picture).await;
            REPORT.pictures.fetch_add(1, Relaxed);
            is_written = false;
        }
        // The device does no such thing, and a long list takes as long as several pictures. So no work that ends, and none
        // that begins after it, waits for this.
        if !is_written && heard.elapsed() > SETTLED {
            write_down(shell);
            is_written = true;
        }
        REPORT.millis.store(millis(Instant::now()), Relaxed);
        REPORT.has_power.store(matches!(five_volts::supply(), State::FromBattery | State::FromCable).into(), Relaxed);
        let next = Timer::at(now + embassy_time::Duration::from_millis(BOUNCE.into()));
        let news = match select3(next, jobs.runner.news(), listener.next()).await {
            Either3::First(()) => None,
            Either3::Second(news) => Some(news),
            Either3::Third(seen) => {
                shell.sd_card(match seen {
                    Seen::Missing => SdCard::Missing,
                    Seen::Reading => SdCard::Reading,
                    Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
                    Seen::Bad(_) => SdCard::Missing,
                });
                None
            }
        };
        if let Some((number, news)) = news {
            if let News::Ended(_) = news
                && let Some((place, held)) = jobs.back.borrow_mut().take()
            {
                shell.give_back(place, held);
            }
            hear(shell, number, news);
            heard = Instant::now();
        }
        now = Instant::now();
        let mut why = Why::LetGo;
        match contacts.read(keys.closed()) {
            Some((key, true)) => {
                power::used(now);
                if key == Key::Back {
                    REPORT.asked.store(millis(now), Relaxed);
                    why = Why::Person;
                }
                shell.down(key, millis(now));
            }
            Some((key, false)) => shell.up(key, millis(now)),
            None => shell.tick(millis(now)),
        }
        go_on(shell, jobs, &mut number, why);
    }
}

fn hear(shell: &mut Shell<System>, number: u32, news: News<Found>) {
    let told = match news {
        News::Fact(found) => Told::Found(found),
        News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
        News::Ended(_) => {
            let ending = ENDING.try_take().flatten();
            let ended = match ending {
                Some(Ending::Done) => 1,
                Some(Ending::Stopped) => 2,
                Some(Ending::Failed(_)) => 3,
                None => 4,
            };
            REPORT.ending.store(ended, Relaxed);
            REPORT.over.fetch_add(1, Relaxed);
            Told::Over(ending.unwrap_or(Ending::Stopped))
        }
    };
    shell.tell(number, told);
}

/// Begins what the shell orders, and stops what it does not want any more.
///
/// The shell says that a job is not wanted, and not why: Back ends it at once, and a key that is up lets a command go out
/// whole.
fn go_on(shell: &mut Shell<System>, jobs: &Jobs, number: &mut u32, why: Why) {
    if let Some(going) = jobs.runner.front() {
        if !shell.wants(going) {
            // It says no only while this one goes on. A command goes out whole, also when its key is up before that begins.
            let is_command = SENDS.load(Relaxed) == going;
            jobs.runner.stop(going, if is_command { why } else { Why::Person });
        }
        return;
    }
    let next = *number + 1;
    let Some(order) = shell.order(|_| Some(next)) else { return };
    *number = next;
    let effect = order.work.effect();
    let Ok(order) = shell.whole(order) else {
        shell.tell(next, Told::Over(Ending::Stopped));
        return;
    };
    let needs = order.work.look::<oxiflipper_area_infrared::Infrared>().map_or(Needs::NOTHING, jobs::infrared::needs);
    SENDS.store(if effect == Effect::Sends { next } else { 0 }, Relaxed);
    ENDING.reset();
    REPORT.began.fetch_add(1, Relaxed);
    let held = shell.lend(order.place);
    // Nobody else has any of the hardware here, and no job goes on.
    if jobs.runner.start(Job { number: next, effect, needs, work: (order, held) }).is_err() {
        shell.tell(next, Told::Over(Ending::Failed(ProblemCode::Busy)));
    }
}

/// The number of the job that sends, if the one in front does.
static SENDS: AtomicU32 = AtomicU32::new(0);

/// Made here and not in the task, which would need the room for a second one on the stack each time that it runs. It is in
/// the arena, because the stack needs the room beside all that is always there.
#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is in a block of its own")]
fn shell(arena: &'static Arena) -> &'static mut Shell<System> {
    // To look at what went out takes longer than the device waits for a key.
    let mut settings = Settings::default();
    settings.lock.after = LockAfter::Never;
    settings.display.stays_lit = StaysLit::Always;
    let shell = Shell::new_in(place(arena), || System::new(in_flash(arena)), settings);
    shell.condition = Some(platform::condition::now(&shell.settings.clock));
    shell.sd_card(SdCard::Reading);
    shell
}

/// The screen as a program reads it, for whoever presses the keys.
fn write_down(shell: &mut Shell<System>) {
    REPORT.stack_left.store(stack_left(), Relaxed);
    let was = REPORT.is_begun.load(Relaxed);
    REPORT.is_begun.store(was.wrapping_add(1), Relaxed);
    let mut pen = Pen(0);
    let mut first = 0;
    // An answer has only some of the rows.
    while let Some(next) = shell.look(first).lend(|screen| {
        if first == 0 {
            let title = screen.title.map_or("", |title| title.text);
            _ = writeln!(pen, "{}\n{title}", screen.name);
        }
        match &screen.content {
            ScreenContent::Rows(rows) => {
                for row in rows.rows {
                    let mark = if row.is_selected { '>' } else { ' ' };
                    let text = row.text.map_or("", |text| text.text);
                    _ = writeln!(pen, "{mark}{text}|{}", row.value);
                }
                let next = first + rows.rows.len();
                (!rows.rows.is_empty() && next < rows.count as usize).then_some(next)
            }
            ScreenContent::Lines(lines) => {
                for line in lines.lines {
                    _ = writeln!(pen, "-{}", line.text);
                }
                None
            }
            ScreenContent::Unknown => None,
        }
    }) {
        first = next;
    }
    REPORT.length.store(pen.0 as u32, Relaxed);
    REPORT.is_written.store(was.wrapping_add(1), Relaxed);
}

struct Pen(usize);

impl fmt::Write for Pen {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            REPORT.text.get(self.0).ok_or(fmt::Error)?.store(byte, Relaxed);
            self.0 += 1;
        }
        Ok(())
    }
}

/// How much of the stack was never used, in bytes.
fn stack_left() -> u32 {
    let end = END_OF_STACK.load(Relaxed);
    // SAFETY: all of it is memory.
    let is_free = |at: &usize| unsafe { end.add(*at).read_volatile() } == PAINT;
    (0..STACK).take_while(is_free).count() as u32 * 4
}

/// The clock of the interface goes round every 49 days, which it allows for.
fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}
