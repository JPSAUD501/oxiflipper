// SPDX-License-Identifier: GPL-3.0-only

//! The Sub-GHz area over its real radio: its screens in the shell, its files on the card, and each job begun from what the
//! shell orders, as the device does it with every area. scripts/subghz-jobs/run.py runs it in the emulator, reads the
//! screen from the memory, presses the keys, and looks from outside at what the chip does.
//!
//! Nothing here starts by itself: what is on the air began with OK on a screen that said so. A4 high drops the job that
//! goes on where it is, and B3 high is somebody else who takes the bench.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    cell::Cell,
    fmt::{self, Write as _},
    mem::{self, MaybeUninit},
    pin::pin,
    sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{
    block_on,
    join::join4,
    select::{Either, select},
};
use embassy_stm32::{
    gpio::{Input, Pull},
    interrupt,
    interrupt::InterruptExt,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{End, Job, Needs, News, Progress, Runner, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_subghz as subghz;
use oxiflipper_card::{State, Step};
use oxiflipper_cc1101::Region;
use oxiflipper_design::Turn;
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_ports::{Desk, Files, SerialPins, codes::Cipher, serve};
use oxiflipper_protocol::oxi::{ProblemCode, ScreenContent};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    BadCard, Ending, Language, OPEN, Order, Permit, Place, Rooms, SdCard, Settings, Shell, Told, Work as _,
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
#[path = "../src/ports/codes.rs"]
mod codes;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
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
#[path = "../src/log.rs"]
mod log;
#[path = "../src/ports/mod.rs"]
mod ports;
#[path = "../src/ports/radio_desk.rs"]
mod radio_desk;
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
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use board::Board;
use keys::Keys;
use ports::radio::Law;
use radios::subghz::{airtime, region};
use shared::Shared;

oxiflipper_ui::areas! {
    first home: Home = home::Home;
    subghz: Subghz = subghz::Subghz;
}

/// What a job of this area is, for whoever runs it.
struct Todo {
    work: subghz::Work,
    permit: Option<Permit>,
    place: Place,
}

type Jobs = Runner<Todo, subghz::Found, 4>;

/// How much text of a screen there is room for.
const TEXT: usize = 1024;

/// The script finds it by its mark, and has the same order.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Odd while the text is written.
    sequence: AtomicU32,
    /// In milliseconds.
    now: AtomicU32,
    begun: AtomicU32,
    over: AtomicU32,
    /// How the last one ended: 1 by itself, 2 when it was stopped, 3 when it was dropped, and 100 and its code when it
    /// failed.
    ending: AtomicU32,
    /// From the moment that the last one was to stop until all of it was free, in microseconds.
    rest: AtomicU32,
    /// Somebody else had the bench so often, and got it after so many microseconds.
    rivals: AtomicU32,
    waited: AtomicU32,
    /// In bytes: the future of a job, with the radio, and all that runs here; and what the shell and the works keep.
    job: AtomicU32,
    all: AtomicU32,
    shell: AtomicU32,
    held: AtomicU32,
    /// Where the 512 samples of the speaker are, in halves of a word. 0 is silence.
    samples: AtomicU32,
    length: AtomicU32,
    text: [AtomicU8; TEXT],
}

static REPORT: Report = Report {
    mark: *b"oxi subghz jobs\0",
    sequence: AtomicU32::new(0),
    now: AtomicU32::new(0),
    begun: AtomicU32::new(0),
    over: AtomicU32::new(0),
    ending: AtomicU32::new(0),
    rest: AtomicU32::new(0),
    rivals: AtomicU32::new(0),
    waited: AtomicU32::new(0),
    job: AtomicU32::new(0),
    all: AtomicU32::new(0),
    shell: AtomicU32::new(0),
    held: AtomicU32::new(0),
    samples: AtomicU32::new(0),
    length: AtomicU32::new(0),
    text: [const { AtomicU8::new(0) }; TEXT],
};

/// Writes the text of the report. What there is no room for is left out.
struct Page(usize);

impl fmt::Write for Page {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            let Some(place) = REPORT.text.get(self.0) else { break };
            place.store(byte, Relaxed);
            self.0 += 1;
        }
        Ok(())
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
    // Before anything else is on the stack, because each takes there as much as it keeps while it is made.
    let arena = defmt::unwrap!(Arena::take());
    let (shell, rooms) = (shell(&arena), rooms(&arena));
    start(Kept { shell, rooms, desk: radio_desk(&arena) });
    loop {
        asm::wfi();
    }
}

/// What is in the arena, because what is always there has no room for it.
struct Kept {
    shell: &'static mut Shell<System>,
    rooms: &'static mut Rooms<Held, OPEN>,
    desk: radio_desk::Desk,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start(kept: Kept) {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    let keeper: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(run(shared, keeper, board.identity.region, board.keys, kept)));
}

/// A place in the arena, for ever.
fn place<T>(arena: &Arena) -> &'static mut MaybeUninit<T> {
    let block = defmt::unwrap!(arena.block(Layout::new::<T>()));
    let mut place = block.start().cast();
    mem::forget(block);
    // SAFETY: the block has the size and the alignment, and as nobody gives it back it is nobody else's.
    unsafe { place.as_mut() }
}

#[inline(never)]
fn shell(arena: &Arena) -> &'static mut Shell<System> {
    Shell::new_in(place(arena), System::default, Settings::new(Language::English, Turn::Landscape))
}

#[inline(never)]
fn rooms(arena: &Arena) -> &'static mut Rooms<Held, OPEN> {
    place(arena).write(Rooms::default())
}

#[inline(never)]
fn radio_desk(arena: &Arena) -> radio_desk::Desk {
    let edges = place(arena).write([const { [const { AtomicU32::new(0) }; 512] }; 2]);
    let samples = place(arena).write([const { AtomicU16::new(0) }; 512]);
    REPORT.samples.store(samples.as_ptr() as u32, Relaxed);
    radio_desk::Desk::new(edges, samples)
}

#[embassy_executor::task]
async fn run(
    shared: &'static Shared,
    keeper: &'static card::Keeper,
    factory: Option<identity::Region>,
    keys: keys::Wires,
    kept: Kept,
) {
    let Kept { shell, rooms, desk: radio } = kept;
    REPORT.shell.store(size_of_val(shell) as u32, Relaxed);
    REPORT.held.store(size_of_val(rooms) as u32, Relaxed);
    // As the firmware does it at its start.
    radios::rest(&mut *shared.bench.take().await);
    // The file of the region is on the card, and the jobs wait for it.
    let region = loop {
        match keeper.state() {
            State::Ready { .. } => break read_region(keeper, factory).await,
            State::Unread { .. } | State::Released => break region(factory, None),
            State::Empty | State::Starting => Timer::after_millis(20).await,
        }
    };
    let airtime = airtime();
    let law = Law { region: region.as_ref(), airtime: &airtime };

    let (jobs, desk) = (Jobs::new(), Desk::new());
    let mut header = shared.header.take().await;
    let header = &mut *header;
    let drops = Input::new(header.a4.reborrow(), Pull::Down);
    let comes = Input::new(header.b3.reborrow(), Pull::Down);
    let (ended, asked) = (Cell::new(None), Cell::new(None));
    let works = Works { shared, law, jobs: &jobs, desk: &desk, ended: &ended, asked: &asked, drops: &drops };
    let interface = Interface { shell, jobs: &jobs, keeper, ended: &ended, asked: &asked, number: 0 };
    // Each is pinned where it is, because one that moves is there twice.
    let all = pin!(join4(
        async { serve(async || keeper.files().await, &[&desk], &Clock).await },
        works.run(radio, rooms),
        interface.run(Keys::new(keys)),
        rival(shared, &jobs, &comes),
    ));
    REPORT.all.store(size_of_val(&*all) as u32, Relaxed);
    all.await;
}

async fn read_region(keeper: &card::Keeper, factory: Option<identity::Region>) -> Option<Region> {
    let mut files = keeper.files().await;
    let mut bytes = [0; 256];
    let length = match files.open(".int/.region_data").await {
        Ok(mut file) => files.read(&mut file, 0, &mut bytes).await.ok(),
        Err(_) => None,
    };
    region(factory, length.map(|length| &bytes[..length]))
}

/// The task that does the work of the area.
struct Works<'r> {
    shared: &'static Shared,
    law: Law<'r>,
    jobs: &'r Jobs,
    desk: &'r Desk,
    /// How the last one ended, unless it was dropped.
    ended: &'r Cell<Option<Result<(), ProblemCode>>>,
    asked: &'r Cell<Option<Instant>>,
    drops: &'r Input<'r>,
}

impl Works<'_> {
    async fn run(self, mut radio: radio_desk::Desk, rooms: &mut Rooms<Held, OPEN>) {
        let Shared { bench, speaker, random, .. } = self.shared;
        loop {
            let (running, Todo { work, permit, place }) = self.jobs.next().await;
            REPORT.begun.fetch_add(1, Relaxed);
            let held = rooms.of(place).subghz();
            let (stop, tell, changes) = (running.stop(), running.tell::<subghz::Found>(), running.changes());
            let mut codes = codes::Codes::default();
            let ended = {
                let job = pin!(running.run(&Clock, || {
                    radio.lend(bench, speaker, self.law, work.copies(), async |radio| {
                        let tools = subghz::Tools {
                            files: Files::new(self.desk),
                            clock: &Clock,
                            radio,
                            gps: &mut NoGps,
                            cipher: &mut NoKeys,
                            codes: &mut codes,
                            random: &Random(random),
                            permit: permit.as_ref(),
                            language: Language::English,
                            change: &|| changes.take().map(|todo| todo.work),
                        };
                        subghz::work(&work, tools, held, stop, &tell).await
                    })
                }));
                REPORT.job.fetch_max(size_of_val(&*job) as u32, Relaxed);
                let dropped = async {
                    while self.drops.is_low() {
                        Timer::after_millis(1).await;
                    }
                    self.asked.set(Some(Instant::now()));
                };
                match select(job, dropped).await {
                    Either::First(ended) => ended,
                    Either::Second(()) => None,
                }
            };
            if let Some(asked) = self.asked.take() {
                REPORT.rest.store(asked.elapsed().as_micros() as u32, Relaxed);
            }
            self.ended.set(ended);
        }
    }
}

/// Somebody who needs the bench at once, such as a program that reads a card.
async fn rival(shared: &Shared, jobs: &Jobs, comes: &Input<'_>) {
    loop {
        while comes.is_low() {
            Timer::after_millis(1).await;
        }
        let since = Instant::now();
        if let Some(number) = jobs.front().filter(|_| jobs.lend(Needs::NFC).is_err()) {
            jobs.stop(number, Why::Link(ProblemCode::Busy));
        }
        let bench = shared.bench.take().await;
        REPORT.waited.store(since.elapsed().as_micros() as u32, Relaxed);
        REPORT.rivals.fetch_add(1, Relaxed);
        drop(bench);
        while comes.is_high() {
            Timer::after_millis(1).await;
        }
    }
}

struct Interface<'r> {
    shell: &'static mut Shell<System>,
    jobs: &'r Jobs,
    keeper: &'static card::Keeper,
    ended: &'r Cell<Option<Result<(), ProblemCode>>>,
    asked: &'r Cell<Option<Instant>>,
    number: u32,
}

impl Interface<'_> {
    async fn run(mut self, keys: Keys) {
        let mut contacts = Contacts::default();
        let mut card = None;
        let mut told = Instant::MIN;
        loop {
            let now = Instant::now();
            let time = now.as_millis() as u32;
            match contacts.read(keys.closed()) {
                Some((key, true)) => self.shell.down(key, time),
                Some((key, false)) => self.shell.up(key, time),
                None => self.shell.tick(time),
            }
            let state = card_of(self.keeper.state());
            if card.replace(state) != Some(state) {
                self.shell.sd_card(state);
            }
            if let Some(pattern) = self.shell.started() {
                feedback::play(pattern);
            }
            self.follow_job();
            self.begin_job();
            if now >= told {
                told = now + Duration::from_millis(50);
                // Nothing is in the menu here, so the area opens as a favorite opens it.
                if self.shell.look(0).name().starts_with("home.") && matches!(state, SdCard::Ready { .. }) {
                    _ = self.shell.open("subghz", None);
                }
                self.tell(time);
            }
            Timer::after_millis(5).await;
        }
    }

    fn begin_job(&mut self) {
        loop {
            let (jobs, next) = (self.jobs, self.number + 1);
            let Some(order) = self.shell.order(|_| jobs.front().is_none().then_some(next)) else { return };
            self.number = next;
            let Order { number, work, permit, place, .. } = order;
            match work {
                // The first screens have nothing to do with this test, and find nothing.
                Work::Home(work) => {
                    let found = match work {
                        home::Work::Things => home::Found::Things(false),
                        _ => home::Found::Count(0),
                    };
                    self.shell.tell(number, Told::Found(Found::Home(found)));
                    self.shell.tell(number, Told::Over(Ending::Done));
                }
                Work::Subghz(work) => {
                    let (effect, needs) = (work.effect(), work.needs());
                    if jobs.start(Job { number, effect, needs, work: Todo { work, permit, place } }).is_err() {
                        self.shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy)));
                    }
                }
            }
        }
    }

    fn follow_job(&mut self) {
        if let Some(number) = self.jobs.front() {
            if let Some(Order { work: Work::Subghz(work), permit, place, .. }) = self.shell.change(number) {
                self.jobs.change(number, Todo { work, permit, place });
            }
            if !self.shell.wants(number) {
                // Back wins over the key that is let go.
                let why = if self.shell.is_stopping() { Why::Person } else { Why::LetGo };
                if self.jobs.stop(number, why) && self.asked.get().is_none() {
                    self.asked.set(Some(Instant::now()));
                }
            }
        }
        while let Poll::Ready((number, news)) = self.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Subghz(found)),
                News::Progress(Progress { done, total }) => Told::Progress { done, total },
                News::Ended(end) => Told::Over(self.ending(end)),
            };
            self.shell.tell(number, told);
        }
    }

    fn ending(&self, End { why, .. }: End) -> Ending {
        let (code, ending) = match (why, self.ended.take()) {
            (Some(Why::Link(code)), _) | (_, Some(Err(code))) => (100 + code as u32, Ending::Failed(code)),
            (None, Some(Ok(()))) => (1, Ending::Done),
            (Some(_), Some(Ok(()))) => (2, Ending::Done),
            (Some(_), None) => (3, Ending::Stopped),
            // Nobody asked it to, so whoever waits for it hears that it went wrong.
            (None, None) => (3, Ending::Failed(ProblemCode::Failed)),
        };
        REPORT.ending.store(code, Relaxed);
        REPORT.over.fetch_add(1, Relaxed);
        ending
    }

    /// What the person sees, as a program reads it.
    fn tell(&mut self, time: u32) {
        REPORT.sequence.fetch_add(1, Relaxed);
        REPORT.now.store(time, Relaxed);
        let mut page = Page(0);
        let mut first = 0;
        loop {
            let count = self.shell.look(first).lend(|screen| {
                if first == 0 {
                    let [title, ok] =
                        [screen.title.map_or("", |title| title.text), screen.ok.map_or("", |action| action.label)];
                    // The page takes all of it, or as much as there is room for.
                    _ = writeln!(page, "{}\n{:?}\n{title}\n{ok}", screen.name, screen.says);
                }
                match screen.content {
                    ScreenContent::Rows(rows) => {
                        // The selected one always comes, wherever it is.
                        for row in rows.rows {
                            let mark = if row.is_selected { '>' } else { ' ' };
                            let text = row.text.map_or("", |text| text.text);
                            _ = writeln!(page, "{mark}{}\t{text}\t{}", row.node, row.value);
                        }
                        rows.count as usize
                    }
                    ScreenContent::Lines(lines) => {
                        lines.lines.iter().for_each(|line| _ = writeln!(page, "={}", line.text));
                        0
                    }
                    ScreenContent::Unknown => 0,
                }
            });
            first += 5;
            if first >= count {
                break;
            }
        }
        REPORT.length.store(page.0 as u32, Relaxed);
        REPORT.sequence.fetch_add(1, Relaxed);
    }
}

fn card_of(state: State) -> SdCard {
    match state {
        State::Empty | State::Released => SdCard::Missing,
        State::Starting => SdCard::Reading,
        State::Ready { .. } => SdCard::Ready { serial: 1, has_trash: false },
        State::Unread { step, .. } => SdCard::Bad(match step {
            Step::Start => BadCard::Start,
            Step::Read => BadCard::Read,
            Step::FileSystem => BadCard::FileSystem,
        }),
    }
}

struct Clock;

impl oxiflipper_ports::Clock for Clock {
    fn now(&self) -> u64 {
        Instant::now().as_millis()
    }

    fn date(&self) -> Stamp {
        let now = calendar::now();
        Stamp { year: now.year, month: now.month, day: now.day, hour: now.hour, minute: now.minute, second: now.second }
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        let moment = Instant::from_millis(moment);
        if Instant::now() >= moment {
            return Poll::Ready(());
        }
        embassy_time_driver::schedule_wake(moment.as_ticks(), cx.waker());
        Poll::Pending
    }
}

/// It waits for the numbers, a few microseconds each. No second core runs here that could have the part meanwhile.
struct Random<'r>(&'r random::Random);

impl oxiflipper_ports::Random for Random<'_> {
    fn fill(&self, bytes: &mut [u8]) {
        block_on(self.0.fill(bytes));
    }
}

/// None is on the pins of the emulator.
struct NoGps;

impl oxiflipper_ports::Gps for NoGps {
    fn listen(&mut self, _on: SerialPins, _speed: u32) {}

    fn read(&mut self, _into: &mut [u8]) -> usize {
        0
    }

    fn rest(&mut self) {}
}

/// There are no keys of makers on the card of the test, so nothing is there to open.
struct NoKeys;

impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}
