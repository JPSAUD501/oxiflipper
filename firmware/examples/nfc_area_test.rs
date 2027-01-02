// SPDX-License-Identifier: GPL-3.0-only

//! The jobs of the NFC area over the drivers of the device, begun by the shell as the person gets there with the keys, or
//! because a program asks. The files are those of the SD card. scripts/nfc-area-test/run.py runs it in the emulator: it presses
//! the keys, reads what the screen says, holds cards and readers to it, and says whether what goes over the air and into the
//! files is what the area says.
//!
//! It sends nothing by itself. The script writes what a program asks for into the memory, as the link would hand it over, and
//! a word there drops the job that goes on where it is.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    cell::Cell,
    fmt::{self, Write as _},
    future::Future,
    mem::{ManuallyDrop, MaybeUninit, size_of},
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
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{Job, News, Runner, Tell, Why};
use oxiflipper_card::Seen;
use oxiflipper_design::Key;
use oxiflipper_parts::{identity::Panel, keys::Contacts};
use oxiflipper_ports::{
    Files as Card, Pool,
    mods::{Answer, Ask, Mods, Shelf, Trouble},
};
use oxiflipper_ui::{
    Ending, Order, Place, SdCard, Settings, Shell, Ticket, Told, Work as _,
    oxi::{ProblemCode, Request, ScreenContent},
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
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/jobs"]
mod jobs {
    pub mod nfc;
}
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
    pub mod card;
    pub mod condition;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    pub mod files;
    pub mod near;
    pub mod random;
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
use in_flash::{InFlash, in_flash};
use keys::Keys;
use ports::{clock::Ticking, files::OwnDesk};
use shared::Shared;
use signals::Rings;

/// The first screen has the cards that are saved as favorites, because the chip has no room for the area of files too.
mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        nfc: Nfc = oxiflipper_area_nfc::Nfc;
    }
}

use areas::System;
use rooms::Erased;
use slips::{Found, Work};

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
    /// How many of them left something on, and what the last of these left.
    restless: AtomicU32,
    left_on: AtomicU32,
    /// By the same clock: when Back went down, or something came from outside, and when the first job after that was at
    /// rest.
    asked: AtomicU32,
    rested: AtomicU32,
    /// How that one ended: 1 by itself, 2 because somebody stopped it, 3 with a problem, and 4 was dropped.
    ending: AtomicU32,
    /// In bytes: the largest future of a job with its drivers, and what nobody ever used of the stack.
    future: AtomicU32,
    stack_left: AtomicU32,
    /// How many questions of a program were heard, and whether the last one was taken as a job. If not, what the program is
    /// told is there already.
    answered: AtomicU32,
    is_job: AtomicU32,
    /// What run.py wants: 0 is nothing, 1 is what is in the letter, and 2 is that the job is dropped.
    wish: AtomicU32,
    letter_length: AtomicU32,
    letter: [AtomicU8; 640],
    screen: Page<1024>,
    /// What the shell gives to the program that asked.
    found: Page<1024>,
}

static REPORT: Report = Report {
    mark: *b"oxi nfc area 01\0",
    millis: AtomicU32::new(0),
    pictures: AtomicU32::new(0),
    began: AtomicU32::new(0),
    over: AtomicU32::new(0),
    restless: AtomicU32::new(0),
    left_on: AtomicU32::new(0),
    asked: AtomicU32::new(0),
    rested: AtomicU32::new(0),
    ending: AtomicU32::new(0),
    future: AtomicU32::new(0),
    stack_left: AtomicU32::new(0),
    answered: AtomicU32::new(0),
    is_job: AtomicU32::new(0),
    wish: AtomicU32::new(0),
    letter_length: AtomicU32::new(0),
    letter: [const { AtomicU8::new(0) }; 640],
    screen: Page::new(),
    found: Page::new(),
};

/// A text that is read while it is written. It is whole when both numbers are the same.
#[repr(C)]
struct Page<const LENGTH: usize> {
    is_written: AtomicU32,
    length: AtomicU32,
    text: [AtomicU8; LENGTH],
    is_begun: AtomicU32,
}

impl<const LENGTH: usize> Page<LENGTH> {
    const fn new() -> Self {
        Self {
            is_written: AtomicU32::new(0),
            length: AtomicU32::new(0),
            text: [const { AtomicU8::new(0) }; LENGTH],
            is_begun: AtomicU32::new(0),
        }
    }

    fn write(&self, words: impl FnOnce(&mut Pen<'_>)) {
        let next = self.is_begun.load(Relaxed).wrapping_add(1);
        self.is_begun.store(next, Relaxed);
        let mut pen = Pen { text: &self.text, at: 0 };
        words(&mut pen);
        self.length.store(pen.at as u32, Relaxed);
        self.is_written.store(next, Relaxed);
    }
}

struct Pen<'p> {
    text: &'p [AtomicU8],
    at: usize,
}

impl fmt::Write for Pen<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.text.get(self.at).ok_or(fmt::Error)?.store(byte, Relaxed);
            self.at += 1;
        }
        Ok(())
    }
}

/// The jobs of the screen. How a job ended goes beside its news, which only say whether it did.
static ENDING: Signal<CriticalSectionRawMutex, Option<Ending>> = Signal::new();
static DROP: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Where the shell is made, because it is too large to be moved there.
type Room = MaybeUninit<Shell<System<InFlash>>>;
/// A work, with the memory of its area.
type Given = (Order<Work>, Erased<()>);
type Jobs = Runner<Given, Found, 2>;

/// What the last work had of its area, on the way back.
type Over = Cell<Option<(Place, Erased<()>)>>;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

/// How long the stack is, in words.
const STACK: usize = 12 * 1024;
// So the other one only has to do until then: see build.rs.
core::arch::global_asm!(".global _least_stack", ".set _least_stack, 0");
/// What nobody used of it yet.
const PAINT: u32 = 0xcccc_cccc;

/// The stack is in the part of the RAM that is for what comes and goes, because the rest of the RAM has no room for it
/// beside what the drivers and the jobs hold.
static END_OF_STACK: AtomicPtr<u32> = AtomicPtr::new(ptr::null_mut());
static ARENA: AtomicPtr<Arena> = AtomicPtr::new(ptr::null_mut());

#[cortex_m_rt::entry]
fn main() -> ! {
    let arena: &'static mut Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    ARENA.store(arena, Relaxed);
    // SAFETY: that is where it is, for good, and nobody changes it by itself.
    let block = unsafe { &*ARENA.load(Relaxed) }.block(Layout::new::<[u64; STACK / 2]>());
    let block = ManuallyDrop::new(defmt::unwrap!(block));
    let end = block.start().cast::<u32>().as_ptr();
    END_OF_STACK.store(end, Relaxed);
    // SAFETY: the block is only for this, and nobody comes back to what is on the stack until now.
    unsafe {
        (0..STACK).for_each(|at| end.add(at).write_volatile(PAINT));
        asm::bootstrap(end.add(STACK), go as *const u32)
    }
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
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, .. } = platform::card::start(tasks, keeper, &Ticking);
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    let jobs: &Jobs = defmt::unwrap!(cortex_m::singleton!(: Jobs = Runner::new()));
    let over: &Over = defmt::unwrap!(cortex_m::singleton!(: Over = Cell::new(None)));
    tasks.spawn(defmt::unwrap!(work(jobs, over, shared, pool, front)));
    tasks.spawn(defmt::unwrap!(outside()));
    tasks.spawn(defmt::unwrap!(interface((jobs, over), keeper, shared, display, panel, keys)));
}

/// The task that has the drivers.
#[embassy_executor::task]
async fn work(jobs: &'static Jobs, over: &'static Over, shared: &'static Shared, random: &'static Pool, desk: OwnDesk) {
    let mut desk = desk;
    let memory = cortex_m::singleton!(
        : [[AtomicU32; jobs::nfc::PLACES]; 2] = [const { [const { AtomicU32::new(0) }; jobs::nfc::PLACES] }; 2]
    );
    let mut rings = Rings::new(defmt::unwrap!(memory));
    loop {
        let (running, (Order { work, permit, place, .. }, mut held)) = jobs.next().await;
        DROP.reset();
        let (stop, clock) = (running.stop(), &Ticking);
        let ending = match (work.look::<oxiflipper_area_nfc::Nfc>(), work.look::<oxiflipper_area_home::Home>()) {
            (Some(on), _) => {
                let held = defmt::unwrap!(held.held::<oxiflipper_area_nfc::Nfc>());
                let telling = work.telling::<oxiflipper_area_nfc::Nfc>(running.tell());
                let tell = Tell::new(&telling);
                let files = Card::new(desk.card());
                let job = || {
                    let permit = permit.as_ref();
                    let lent = jobs::nfc::Lent { shared, rings: &mut rings, random, files, held };
                    weighed(jobs::nfc::work(on, permit, lent, stop, &tell))
                };
                match select(running.run(clock, job), DROP.wait()).await {
                    Either::First(ending) => ending,
                    Either::Second(()) => None,
                }
            }
            (_, Some(on)) => {
                let telling = work.telling::<oxiflipper_area_home::Home>(running.tell());
                let tell = Tell::new(&telling);
                let mut found = heapless::Vec::<_, 8>::new();
                let mut files = Card::new(desk.card());
                let mut mods = Mods::new(&NoMods);
                let is_there = |_: &str| true;
                let done = running
                    .run(clock, || async {
                        let mut tell = |new| _ = found.push(new);
                        oxiflipper_area_home::run(&mut files, &mut mods, on, &is_there, &mut tell).await
                    })
                    .await;
                for found in found {
                    tell.fact(found).await;
                }
                done.map(|done| done.map_or_else(Ending::Failed, |()| Ending::Done))
            }
            _ => Some(Ending::Failed(ProblemCode::Unsupported)),
        };
        over.set(Some((place, held)));
        ENDING.signal(ending);
        note_rest();
        drop(running);
    }
}

/// Nobody installs a mod here.
struct NoMods;

impl Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>> {
        Poll::Ready(Err(Trouble::NotFound))
    }

    fn give_up(&self) {}
}

fn weighed<F: Future>(future: F) -> F {
    REPORT.future.fetch_max(size_of::<F>() as u32, Relaxed);
    future
}

/// Somebody wants the job that goes on to end.
fn note_asked(now: Instant) {
    REPORT.asked.store(millis(now), Relaxed);
    REPORT.rested.store(0, Relaxed);
    REPORT.ending.store(0, Relaxed);
}

/// The bus, the timer, the channels and the line of the chip have to be as if nobody had used them. run.py asks the chip
/// itself.
fn note_rest() {
    if REPORT.rested.load(Relaxed) == 0 {
        REPORT.rested.store(millis(Instant::now()), Relaxed);
    }
    let dma = pac::DMA2;
    let left_on = [
        (0..2).any(|channel| dma.ch(channel).cr().read().en()),
        pac::RCC.apb2enr().read().spi1en(),
        pac::RCC.apb1enr1().read().tim2en(),
        pac::EXTI.cpu(0).imr(0).read().0 & 1 << 2 != 0,
    ];
    let left_on = left_on.into_iter().rev().fold(0, |all, is_on| all << 1 | u32::from(is_on));
    if left_on != 0 {
        REPORT.restless.fetch_add(1, Relaxed);
        REPORT.left_on.store(left_on, Relaxed);
    }
}

const A_LETTER: u32 = 1;
const A_DROP: u32 = 2;

/// Drops the job when run.py says so, in the middle of whatever goes on.
#[embassy_executor::task]
async fn outside() {
    loop {
        Timer::after_millis(1).await;
        if REPORT.wish.load(Relaxed) == A_DROP {
            REPORT.wish.store(0, Relaxed);
            note_asked(Instant::now());
            DROP.signal(());
        }
    }
}

/// The loop of `interface.rs`, with somebody who does the works.
#[embassy_executor::task]
async fn interface(
    lent: (&'static Jobs, &'static Over),
    keeper: &'static card::Keeper,
    shared: &'static Shared,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
) {
    let (jobs, over) = lent;
    display::start(display, &shared.display_and_card, panel);
    let (keys, mut contacts) = (Keys::new(keys), Contacts::default());
    let mut listener = defmt::unwrap!(keeper.listen());
    let shell = shell();
    let mut now = Instant::now();
    shell.start_up(millis(now));
    let mut number = 0;
    let mut waiting = None;
    loop {
        if shell.is_due()
            && let Some(picture) = shell.picture()
        {
            display::show(picture).await;
            REPORT.pictures.fetch_add(1, Relaxed);
            // It takes longer than a picture, so nothing else waits for it.
            write_down(shell);
        }
        REPORT.millis.store(millis(Instant::now()), Relaxed);
        let next = Timer::at(now + Duration::from_millis(5));
        let news = match select3(next, jobs.news(), listener.next()).await {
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
            hear(shell, over, number, news);
        }
        now = Instant::now();
        match contacts.read(keys.closed()) {
            Some((key, true)) => {
                power::used(now);
                if key == Key::Back {
                    note_asked(now);
                }
                shell.down(key, millis(now));
            }
            Some((key, false)) => shell.up(key, millis(now)),
            None => shell.tick(millis(now)),
        }
        if REPORT.wish.load(Relaxed) == A_LETTER {
            waiting = ask(shell, &mut number);
        }
        go_on(shell, jobs, &mut number, &mut waiting);
    }
}

/// A program asks for what is in the letter. What it is told beside a job, such as the log, comes at once.
fn ask(shell: &mut Shell<System<InFlash>>, number: &mut u32) -> Option<Order<Ticket>> {
    let mut letter = [0; 640];
    letter.iter_mut().zip(&REPORT.letter).for_each(|(byte, from)| *byte = from.load(Relaxed));
    let letter = letter.get(..REPORT.letter_length.load(Relaxed) as usize).unwrap_or_default();
    note_asked(Instant::now());
    let mut request = Request::default();
    let read = oxiflipper_protocol::read(letter, &mut request);
    let is_told = shell.answer(&request, &mut |reply| REPORT.found.write(|pen| _ = write!(pen, "{reply:?}")));
    let order = match read {
        _ if is_told => None,
        Err(why) => {
            REPORT.found.write(|pen| _ = write!(pen, "{why:?}"));
            None
        }
        Ok(()) => match shell.ask(*number + 1, &request, None) {
            Ok(order) => {
                *number += 1;
                REPORT.began.fetch_add(1, Relaxed);
                REPORT.found.write(|_| {});
                Some(order)
            }
            Err(why) => {
                REPORT.found.write(|pen| _ = write!(pen, "{why:?}"));
                None
            }
        },
    };
    REPORT.wish.store(0, Relaxed);
    REPORT.is_job.store(order.is_some().into(), Relaxed);
    REPORT.answered.fetch_add(1, Relaxed);
    order
}

fn hear(shell: &mut Shell<System<InFlash>>, over: &Over, number: u32, news: News<Found>) {
    let is_over = matches!(news, News::Ended(_));
    let told = match news {
        News::Fact(found) => Told::Found(found),
        News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
        News::Ended(_) => {
            let (place, held) = defmt::unwrap!(over.take(), "it never began");
            shell.give_back(place, held);
            let ending = ENDING.try_take().flatten();
            let ended = match ending {
                Some(Ending::Done) => 1,
                Some(Ending::Stopped) => 2,
                Some(Ending::Failed(_)) => 3,
                None => 4,
            };
            if REPORT.ending.load(Relaxed) == 0 {
                REPORT.ending.store(ended, Relaxed);
            }
            Told::Over(ending.unwrap_or(Ending::Stopped))
        }
    };
    shell.tell(number, told);
    // Another work of the same job may come.
    let is_over = is_over && !shell.is_unfinished(number);
    REPORT.found.write(|pen| _ = write!(pen, "{:?}", shell.found()));
    if is_over {
        REPORT.over.fetch_add(1, Relaxed);
    }
}

/// Begins what the shell orders, and stops what it does not want any more. What a program asked for comes first, and what
/// went on before it ends for that.
fn go_on(shell: &mut Shell<System<InFlash>>, jobs: &Jobs, number: &mut u32, waiting: &mut Option<Order<Ticket>>) {
    if let Some(going) = jobs.front() {
        if !shell.wants(going) {
            jobs.stop(going, Why::Person);
        }
        return;
    }
    let next = *number + 1;
    let order = waiting.take().or_else(|| {
        let order = shell.order(|_| Some(next))?;
        // The next work of what a program asked for has the number of that.
        if order.number == next {
            *number = next;
            REPORT.began.fetch_add(1, Relaxed);
        }
        Some(order)
    });
    let Some(order) = order else { return };
    let (number, effect, needs) = (order.number, order.work.effect(), order.work.needs());
    let Ok(order) = shell.whole(order) else {
        // Its screen is gone by now.
        REPORT.over.fetch_add(1, Relaxed);
        return;
    };
    let held = defmt::unwrap!(shell.lend(order.place), "somebody else has it");
    ENDING.reset();
    if jobs.start(Job { number, effect, needs, work: (order, held) }).is_err() {
        shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy)));
    }
}

/// Made here and not in the task, which would need the room for a second one on the stack each time that it runs.
#[inline(never)]
fn shell() -> &'static mut Shell<System<InFlash>> {
    // SAFETY: `main` put it there for good.
    let arena: &'static Arena = unsafe { &*ARENA.load(Relaxed) };
    let block = ManuallyDrop::new(defmt::unwrap!(arena.block(Layout::new::<Room>())));
    // SAFETY: the block has the size and the alignment, and is only for this.
    let place = unsafe { block.start().cast::<Room>().as_mut() };
    let shell = Shell::new_in(place, || System::new(in_flash(arena)), Settings::default());
    shell.condition = Some(platform::condition::now(&shell.settings.clock));
    shell.sd_card(SdCard::Reading);
    shell
}

/// The screen as a program reads it, for whoever presses the keys.
fn write_down(shell: &mut Shell<System<InFlash>>) {
    REPORT.stack_left.store(stack_left(), Relaxed);
    REPORT.screen.write(|pen| {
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
    });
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
