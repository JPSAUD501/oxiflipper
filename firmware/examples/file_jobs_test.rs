// SPDX-License-Identifier: GPL-3.0-only

//! The area of Files on the real card: its screens, its works as `src/jobs/files.rs` does them, and the keeper and the desks
//! of the card below them. scripts/file-jobs-test/run.py runs it in the emulator and presses the keys.
//!
//! What only a program asks for is in `/ext/asks.txt`, one to a line, and is done at the start: see [`Asks`]. The emulator
//! has a cable in at the start. When it is pulled, somebody else takes the card, and gives it back when it is in again.
//!
//! It deletes and moves what is on the card, so it must not run on a device whose card somebody needs.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    future::{Future, pending},
    mem::{self, MaybeUninit},
    pin::pin,
    ptr,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{Job, Needs, News, Runner, Tell, Why};
use oxiflipper_area_files as area;
use oxiflipper_area_home as home;
use oxiflipper_card::{Seen, Step};
use oxiflipper_design::Text;
use oxiflipper_parts::keys::{BOUNCE, Contacts};
use oxiflipper_ports::{Files, Path};
use oxiflipper_ui::{
    BadCard, Ending, Order, SdCard, Settings, Shell, Ticket, Told, Work as _,
    oxi::{
        FileCopy, FileDelete, FileFind, FileMove, FilePack, FileTree, FileUnpack, JobFound, OnTaken, ProblemCode,
        Request, ScreenContent, TrashEmpty, TrashList, TrashRestore,
    },
    settings::{LockAfter, StaysLit},
};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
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
#[allow(dead_code, reason = "this needs only some of it")]
mod display;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "nobody listens")]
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
#[path = "trial/in_flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/jobs"]
mod jobs {
    pub mod files;
}
#[path = "../src/keys.rs"]
mod keys;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod card;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    #[allow(dead_code, reason = "this needs only some of it")]
    pub mod files;
}
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/rooms.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod rooms;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/slips.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod slips;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

/// The first screen, the area on trial, and one that has it pick a file.
mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        files: Files = oxiflipper_area_files::Files;
        badusb: Badusb = oxiflipper_area_badusb::Badusb;
    }
}

use arena::Arena;
use board::Board;
use in_flash::{InFlash, in_flash};
use keys::Keys;
use placed::Placed;
use ports::{
    clock::Ticking,
    files::{Desks, OwnDesk},
};
use rooms::Erased;
use shared::Shared;

type System = areas::System<InFlash>;

const ASKS: usize = 40;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Since the start, by the clock of the firmware.
    millis: AtomicU32,
    /// What the screen says, after each change of it.
    changes: AtomicU32,
    /// Whether the job in front is not over.
    is_busy: AtomicU32,
    /// How far it is, in the measure that it has.
    done: AtomicU32,
    /// How many jobs of the area ended, and how the last one did: see [`code_of`].
    ended: AtomicU32,
    ending: AtomicU32,
    /// How long that one took.
    took: AtomicU32,
    /// How often a work was refused without having begun.
    refused: AtomicU32,
    /// How late the interface was for a look at the keys, at most, and how long after a key its picture was on the display.
    /// In milliseconds, since the last job began.
    latest: AtomicU32,
    slowest: AtomicU32,
    /// How much of the arena is free, now and at least.
    free: AtomicU32,
    least: AtomicU32,
    /// Where the stack begins and how far it can go.
    stack: [AtomicU32; 2],
    /// Whether somebody else has the card.
    is_taken: AtomicU32,
    /// How many of the asks are over, of all.
    asked: AtomicU32,
    asks: AtomicU32,
    /// How many keys went down and came up again.
    keys: AtomicU32,
    name: Words<32>,
    title: Words<64>,
    /// The words of the selected row, or of all when none is, or every line.
    says: Words<256>,
    answers: [Answer; ASKS],
}

#[repr(C)]
struct Words<const SIZE: usize> {
    length: AtomicU32,
    bytes: [AtomicU8; SIZE],
}

impl<const SIZE: usize> Words<SIZE> {
    const fn new() -> Self {
        Self { length: AtomicU32::new(0), bytes: [const { AtomicU8::new(0) }; SIZE] }
    }

    fn set(&self, words: &str) {
        self.length.store(0, Relaxed);
        self.add(words);
    }

    fn add(&self, words: &str) {
        let mut at = self.length.load(Relaxed) as usize;
        for (byte, place) in words.bytes().zip(self.bytes.get(at..).unwrap_or_default()) {
            place.store(byte, Relaxed);
            at += 1;
        }
        self.length.store(at as u32, Relaxed);
    }
}

#[repr(C)]
struct Answer {
    ending: AtomicU32,
    took: AtomicU32,
    /// What a program would get: a number, or the rows.
    number: AtomicU32,
    words: Words<100>,
}

static REPORT: Report = Report {
    mark: *b"oxi file jobs 1\0",
    millis: AtomicU32::new(0),
    changes: AtomicU32::new(0),
    is_busy: AtomicU32::new(0),
    done: AtomicU32::new(0),
    ended: AtomicU32::new(0),
    ending: AtomicU32::new(0),
    took: AtomicU32::new(0),
    refused: AtomicU32::new(0),
    latest: AtomicU32::new(0),
    slowest: AtomicU32::new(0),
    free: AtomicU32::new(0),
    least: AtomicU32::new(u32::MAX),
    stack: [const { AtomicU32::new(0) }; 2],
    is_taken: AtomicU32::new(0),
    asked: AtomicU32::new(0),
    asks: AtomicU32::new(u32::MAX),
    keys: AtomicU32::new(0),
    name: Words::new(),
    title: Words::new(),
    says: Words::new(),
    answers: [const {
        Answer { ending: AtomicU32::new(0), took: AtomicU32::new(0), number: AtomicU32::new(0), words: Words::new() }
    }; ASKS],
};

fn code_of(ending: Ending) -> u32 {
    match ending {
        Ending::Done => 1,
        Ending::Stopped => 2,
        Ending::Failed(code) => 100 + code as u32,
    }
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

unsafe extern "C" {
    // cortex-m-rt says where they are. Only their addresses mean something.
    static _stack_start: u8;
    static _stack_end: u8;
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let ends = [(&raw const _stack_start).addr(), (&raw const _stack_end).addr()];
    REPORT.stack.iter().zip(ends).for_each(|(place, end)| place.store(end as u32, Relaxed));
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    display: display::Wires,
    panel: oxiflipper_parts::identity::Panel,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let card = board.card;
    let parts = Parts { shared, card, display: board.display, panel: board.identity.panel, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, display, panel, keys } = parts;
    let keeper = keeper(card, shared);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let Desks { front, asked, .. } = platform::card::start(tasks, keeper, &Ticking);
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let desk = desk();
    tasks.spawn(defmt::unwrap!(hands(desk, front, keeper, arena)));
    tasks.spawn(defmt::unwrap!(somebody_else(keeper)));
    display::start(display, &shared.display_and_card, panel);
    let seat = Seat { keys: Keys::new(keys), keeper, arena, asked, desk };
    tasks.spawn(defmt::unwrap!(interface(seat)));
}

/// Takes the card with nothing of it mounted, as a computer that sees it as a disk does, or an app.
#[embassy_executor::task]
async fn somebody_else(keeper: &'static card::Keeper) {
    loop {
        cable(true).await;
        cable(false).await;
        let mut files = keeper.files().await;
        if files.system().is_some() {
            _ = files.unmount().await;
        }
        REPORT.is_taken.store(1, Relaxed);
        cable(true).await;
        REPORT.is_taken.store(0, Relaxed);
    }
}

async fn cable(is_there: bool) {
    while power::known().has_cable != is_there {
        Timer::after_millis(20).await;
    }
}

/// Between the one who has the shell and the one who has the card.
struct Desk {
    runner: Runner<(), slips::Found, 4>,
    doing: RefCell<Option<Doing>>,
    ending: Cell<Option<Ending>>,
    /// Lets go of the work where it is.
    drops: Signal<CriticalSectionRawMutex, ()>,
}

struct Doing {
    order: Order<slips::Work>,
    held: Erased<()>,
}

#[inline(never)]
fn desk() -> &'static Desk {
    defmt::unwrap!(cortex_m::singleton!(: Desk = Desk {
        runner: Runner::new(),
        doing: RefCell::new(None),
        ending: Cell::new(None),
        drops: Signal::new(),
    }))
}

#[embassy_executor::task]
async fn hands(desk: &'static Desk, mut front: OwnDesk, keeper: &'static card::Keeper, arena: &'static Arena) {
    loop {
        let (running, ()) = desk.runner.next().await;
        let Some(mut doing) = desk.doing.take() else { continue };
        let ending = {
            let Doing { order: Order { work: given, permit, .. }, held } = &mut doing;
            let (Some(work), Some(held)) = (given.look::<area::Files>(), held.held::<area::Files>()) else { continue };
            let part = given.part().map_or(0, |part| part.part);
            let telling = given.telling::<area::Files>(running.tell());
            let tell = Tell::new(&telling);
            let (card, running) = (front.card(), &running);
            let ending = Cell::new(Ending::Stopped);
            // As large as the largest work, and only there while one goes on.
            let placed = Placed::new(arena, || async {
                let (permit, stop) = (permit.as_ref(), running.stop());
                let how = running
                    .run(&Ticking, || jobs::files::work(part, work, permit, card, keeper, arena, held, stop, &tell))
                    .await;
                ending.set(how.unwrap_or(Ending::Stopped));
            });
            match placed {
                Some(work) => _ = select(work, desk.drops.wait()).await,
                None => ending.set(Ending::Failed(ProblemCode::Busy)),
            }
            ending.get()
        };
        desk.ending.set(Some(ending));
        desk.doing.replace(Some(doing));
    }
}

/// What the interface has.
struct Seat {
    keys: Keys,
    keeper: &'static card::Keeper,
    arena: &'static Arena,
    asked: OwnDesk,
    desk: &'static Desk,
}

/// Made here and not in the task, as in `src/interface.rs`. It stays in the arena, because the works and what the script
/// looks at leave too little of the RAM for the stack.
#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is in a block of its own")]
fn shell(arena: &'static Arena) -> &'static mut Shell<System> {
    let block = defmt::unwrap!(arena.block(Layout::new::<MaybeUninit<Shell<System>>>()));
    // SAFETY: the block is as large as this and lies as it has to, nothing has to be in it, and it is never given back.
    let place = unsafe { block.start().cast::<MaybeUninit<Shell<System>>>().as_mut() };
    mem::forget(block);
    let mut settings = Settings::default();
    // On a busy computer, the script can be slower than any person.
    (settings.display.stays_lit, settings.lock.after) = (StaysLit::Minutes10, LockAfter::Never);
    let shell = Shell::new_in(place, || System::new(in_flash(arena)), settings);
    paint();
    shell.sd_card(SdCard::Reading);
    shell
}

/// Makes what was used of the stack so far look unused again, because to make the shell takes more than any work.
#[inline(never)]
fn paint() {
    let here = 0_u32;
    let (from, to) = ((&raw const _stack_end).addr(), (&raw const here).addr() - 256);
    for place in (from..to).step_by(4) {
        // SAFETY: nobody uses what is so far below this function, and what interrupts it does so for longer than this only
        // when it is over with what it had there.
        unsafe { ptr::with_exposed_provenance_mut::<u32>(place).write_volatile(0xCCCC_CCCC) };
    }
}

/// The loop of `src/interface.rs`, with somebody who does the works.
#[embassy_executor::task]
async fn interface(seat: Seat) {
    let Seat { mut keys, keeper, arena, mut asked, desk } = seat;
    let shell = shell(arena);
    let mut listener = defmt::unwrap!(keeper.listen());
    let asks = defmt::unwrap!(cortex_m::singleton!(: Asks = Asks(Text::default())));
    let mut contacts = Contacts::default();
    let mut now = Instant::now();
    let mut jobs = Jobs { desk, last: 0, began: now, ask: None };
    let mut pressed = None::<Instant>;
    let mut is_open = false;
    loop {
        let planned = now + Duration::from_millis(BOUNCE.into());
        let mut next = pin!(Timer::at(planned));
        while let Either3::First(()) = select3(
            only_if(shell.is_due(), display::is_free()),
            only_if(contacts.is_at_rest(), keys.close()),
            next.as_mut(),
        )
        .await
        {
            if let Some(picture) = shell.picture() {
                display::show(picture).await;
                if let Some(since) = pressed.take() {
                    REPORT.slowest.fetch_max(since.elapsed().as_millis() as u32, Relaxed);
                }
            }
        }
        now = Instant::now();
        REPORT.latest.fetch_max(now.saturating_duration_since(planned).as_millis() as u32, Relaxed);
        REPORT.millis.store(millis(now), Relaxed);

        match contacts.read(keys.closed()) {
            Some((key, true)) => {
                power::used(now);
                pressed = Some(now);
                shell.down(key, millis(now));
            }
            Some((key, false)) => {
                shell.up(key, millis(now));
                REPORT.keys.fetch_add(1, Relaxed);
            }
            None => shell.tick(millis(now)),
        }
        if !shell.is_due() {
            // A key that does nothing has no picture to wait for.
            pressed = None;
        }
        if let Some(seen) = at_once(listener.next()) {
            shell.sd_card(match seen {
                Seen::Missing => SdCard::Missing,
                Seen::Reading => SdCard::Reading,
                Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
                Seen::Bad(step) => SdCard::Bad(match step {
                    Step::Start => BadCard::Start,
                    Step::Read => BadCard::Read,
                    Step::FileSystem => BadCard::FileSystem,
                }),
            });
            if matches!(seen, Seen::Ready { .. }) && !is_open {
                is_open = true;
                asks.read(&mut asked).await;
                REPORT.asks.store(asks.count() as u32, Relaxed);
                defmt::unwrap!(shell.open("files", None).ok(), "there are Files");
                now = Instant::now();
            }
        }
        jobs.round(shell, asks);
        let free = arena.free() as u32;
        REPORT.free.store(free, Relaxed);
        REPORT.least.fetch_min(free, Relaxed);
        tell(shell);
    }
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

/// The value, when it is there already.
fn at_once<T>(future: impl Future<Output = T>) -> Option<T> {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => Some(value),
        Poll::Pending => None,
    }
}

fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}

struct Jobs {
    desk: &'static Desk,
    last: u32,
    began: Instant,
    /// The one of the asks that is being done.
    ask: Option<Going>,
}

struct Going {
    at: usize,
    number: u32,
    how: How,
}

impl Jobs {
    /// Tells the shell what was found, stops what nobody wants any more, and begins what somebody wants now.
    fn round(&mut self, shell: &mut Shell<System>, asks: &Asks) {
        let runner = &self.desk.runner;
        while let Some((number, news)) = at_once(runner.news()) {
            let told = match news {
                News::Fact(found) => Told::Found(found),
                News::Progress(at) => {
                    REPORT.done.store(at.done, Relaxed);
                    Told::Progress { done: at.done, total: at.total }
                }
                News::Ended(_) => {
                    self.is_over(shell, number);
                    continue;
                }
            };
            shell.tell(number, told);
        }
        if let Some(number) = runner.front() {
            let took = self.began.elapsed();
            match &self.ask {
                Some(Going { how: How::Stop(after), .. }) if took >= *after => {
                    shell.stop(number);
                    runner.stop(number, Why::Link(ProblemCode::OtherStopped));
                }
                Some(Going { how: How::Drop(after), .. }) if took >= *after => self.desk.drops.signal(()),
                _ => {}
            }
            if !shell.wants(number) {
                runner.stop(number, Why::Person);
            }
        }
        if runner.front().is_none() {
            self.begin(shell, asks);
        }
        REPORT.is_busy.store(runner.front().is_some().into(), Relaxed);
    }

    fn begin(&mut self, shell: &mut Shell<System>, asks: &Asks) {
        let number = self.last + 1;
        let at = REPORT.asked.load(Relaxed) as usize;
        let order = match asks.get(at).filter(|_| self.ask.is_none()) {
            Some((_, Ask::Open(name))) => match shell.open(name, None) {
                Err(ProblemCode::Busy) => return,
                opened => {
                    let ending = opened.map_or_else(Ending::Failed, |()| Ending::Done);
                    return self.has_answer(at, code_of(ending), shell);
                }
            },
            Some((how, Ask::Request(request))) => match shell.ask(number, &request, None) {
                Ok(order) => {
                    self.ask = Some(Going { at, number, how });
                    order
                }
                // The screen before it did not end yet.
                Err(ProblemCode::Busy) => return,
                Err(code) => return self.has_answer(at, code_of(Ending::Failed(code)), shell),
            },
            None => {
                let Some(order) = shell.order(|_| Some(number)) else { return };
                order
            }
        };
        self.last = number;
        self.start(shell, order);
    }

    fn start(&mut self, shell: &mut Shell<System>, order: Order<Ticket>) {
        let (number, place, effect) = (order.number, order.place, order.work.effect());
        let Ok(order) = shell.whole(order) else {
            REPORT.refused.fetch_add(1, Relaxed);
            shell.tell(number, Told::Over(Ending::Stopped));
            return;
        };
        // It looks for its rows each time that it is on, and has none here.
        if let Some(work) = order.work.look::<home::Home>() {
            let is_first_start = matches!(work, home::Work::Things);
            let found =
                if is_first_start { home::Found::Things(false) } else { home::Found::Row(home::Seen::Count(0)) };
            if let Some(found) = order.work.found::<home::Home>(found) {
                shell.tell(number, Told::Found(found));
            }
            shell.tell(number, Told::Over(Ending::Done));
            return;
        }
        if order.work.look::<area::Files>().is_none() {
            shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Unsupported)));
            return;
        }
        let held = defmt::unwrap!(shell.lend(place), "nobody else has it");
        self.desk.doing.replace(Some(Doing { order, held }));
        self.began = Instant::now();
        REPORT.done.store(0, Relaxed);
        REPORT.latest.store(0, Relaxed);
        REPORT.slowest.store(0, Relaxed);
        let job = Job { number, effect, needs: Needs::NOTHING, work: () };
        defmt::assert!(self.desk.runner.start(job).is_ok(), "the one before is over");
    }

    fn is_over(&mut self, shell: &mut Shell<System>, number: u32) {
        let ending = self.desk.ending.take().unwrap_or(Ending::Stopped);
        if let Some(Doing { order, held, .. }) = self.desk.doing.take() {
            shell.give_back(order.place, held);
        }
        let took = self.began.elapsed().as_millis() as u32;
        REPORT.took.store(took, Relaxed);
        REPORT.ending.store(code_of(ending), Relaxed);
        REPORT.ended.fetch_add(1, Relaxed);
        shell.tell(number, Told::Over(ending));
        if let Some(going) = self.ask.take_if(|going| going.number == number)
            && let Some(answer) = REPORT.answers.get(going.at)
        {
            answer.took.store(took, Relaxed);
            self.has_answer(going.at, code_of(ending), shell);
        }
    }

    /// What a program would hear.
    fn has_answer(&self, at: usize, ending: u32, shell: &Shell<System>) {
        let Some(answer) = REPORT.answers.get(at) else { return };
        let (number, words) = match shell.found().message {
            JobFound::FileFind(rows) | JobFound::FileTree(rows) | JobFound::TrashList(rows) => (rows.next, rows.rows),
            JobFound::FileDelete(result) => (result.number, ""),
            JobFound::TrashRestore(result) => (0, result.path),
            JobFound::TrashEmpty(result) => (result.left, ""),
            _ => (0, ""),
        };
        answer.number.store(number, Relaxed);
        answer.words.set(words);
        answer.ending.store(ending, Relaxed);
        REPORT.asked.store(at as u32 + 1, Relaxed);
    }
}

/// Says what is on the screen, after each change of it.
fn tell(shell: &mut Shell<System>) {
    let mut look = shell.look(0);
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    if LAST.swap(look.revision(), Relaxed) == look.revision() {
        return;
    }
    REPORT.name.set(look.name());
    REPORT.says.set("");
    let mut first = 0;
    loop {
        let is_there = look.lend(|screen| {
            REPORT.title.set(screen.title.map_or("", |title| title.text));
            match screen.content {
                ScreenContent::Rows(rows) => {
                    if let Some(row) = rows.rows.iter().find(|row| row.is_selected) {
                        REPORT.says.set(row.text.map_or("", |text| text.text));
                        return true;
                    }
                    for row in rows.rows {
                        REPORT.says.add(row.text.map_or("", |text| text.text));
                        REPORT.says.add(" ");
                        REPORT.says.add(row.value);
                        REPORT.says.add("\n");
                    }
                    first += rows.rows.len();
                    rows.rows.is_empty() || first >= rows.count as usize
                }
                ScreenContent::Lines(lines) => {
                    for line in lines.lines {
                        REPORT.says.add(line.text);
                        REPORT.says.add("\n");
                    }
                    true
                }
                _ => true,
            }
        });
        if is_there {
            break;
        }
        look = shell.look(first);
    }
    REPORT.changes.fetch_add(1, Relaxed);
}

/// What a program asks for, as `asks.txt` has it: how it ends, when, what it is, and what it is about, with a `|` between
/// them. "stop|500|copy|/ext/a|/ext/b" is a copy that a program stops after half a second.
struct Asks(Text<1536>);

#[derive(Clone, Copy)]
enum How {
    Whole,
    Stop(Duration),
    /// The work is let go of where it is, as when its owner is gone.
    Drop(Duration),
}

enum Ask<'a> {
    Request(Request<'a>),
    /// The screen of an area.
    Open(&'a str),
}

impl Asks {
    /// There are none without the file.
    async fn read(&mut self, desk: &mut OwnDesk) {
        let mut files = Files::new(desk.card());
        let Ok(path) = Path::named("/ext/asks.txt") else { return };
        let Ok(mut file) = files.open(path).await else { return };
        let (mut bytes, mut at) = ([0; 64], 0);
        while let Ok(count @ 1..) = files.read(&mut file, at, &mut bytes).await {
            bytes[..count].iter().for_each(|byte| _ = self.0.push((*byte).into()));
            at += count as u64;
        }
    }

    fn count(&self) -> usize {
        self.0.as_str().lines().count()
    }

    fn get(&self, at: usize) -> Option<(How, Ask<'_>)> {
        let mut words = self.0.as_str().lines().nth(at)?.split('|');
        let mut next = || words.next().unwrap_or_default();
        let (how, after, what, path, to) = (next(), next(), next(), next(), next());
        let number = |words: &str| words.parse().unwrap_or(0);
        let after = Duration::from_millis(number(after).into());
        let how = match how {
            "stop" => How::Stop(after),
            "drop" => How::Drop(after),
            _ => How::Whole,
        };
        let request = match what {
            "open" => return Some((how, Ask::Open(path))),
            "copy" => Request::FileCopy(FileCopy { path, to, on_taken: OnTaken::Refuse }),
            "replace" => Request::FileCopy(FileCopy { path, to, on_taken: OnTaken::Replace }),
            "move" => Request::FileMove(FileMove { path, to, on_taken: OnTaken::Refuse, merge: false }),
            "merge" => Request::FileMove(FileMove { path, to, on_taken: OnTaken::Refuse, merge: true }),
            "pack" => Request::FilePack(FilePack { path, to }),
            "unpack" => Request::FileUnpack(FileUnpack { path, to }),
            "trash" => Request::FileDelete(FileDelete { path, for_good: false }),
            "delete" => Request::FileDelete(FileDelete { path, for_good: true }),
            "restore" => Request::TrashRestore(TrashRestore { number: number(path) }),
            "empty" => Request::TrashEmpty(TrashEmpty { number: number(path) }),
            "find" => Request::FileFind(FileFind { text: path, folder: to, from: 0 }),
            "tree" => Request::FileTree(FileTree { folder: path, depth: 0, from: 0 }),
            _ => Request::TrashList(TrashList { from: 0 }),
        };
        Some((how, Ask::Request(request)))
    }
}
