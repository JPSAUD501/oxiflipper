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
    cell::{Cell, RefCell},
    fmt::{self, Write as _},
    mem::{self, MaybeUninit},
    pin::pin,
    sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{
    join::join3,
    select::{Either, select},
};
use embassy_stm32::{
    gpio::{Level, Pull},
    interrupt,
    interrupt::InterruptExt,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{End, Job, Needs, News, Progress, Runner, Tell, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_subghz as subghz;
use oxiflipper_card::{State, Step};
use oxiflipper_design::Turn;
use oxiflipper_header::{Parts as Pins, Pin};
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_ports::{Files, Folder, Pool, SerialPins, codes::Cipher};
use oxiflipper_protocol::oxi::{ProblemCode, ScreenContent};
use oxiflipper_storage::Error;
use oxiflipper_ui::{
    BadCard, Ending, Language, NewNames, Order, Permit, Place, SdCard, Settings, Shell, Told, Work as _,
    settings::LockAfter,
};
use panic_probe as _;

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
    pub mod region;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    pub mod codes;
    pub mod ears;
    pub mod files;
    pub mod radio;
    pub mod radio_desk;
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
use beside::beyond;
use board::Board;
use header::{Loose, owner::Ask};
use in_flash::{InFlash, in_flash};
use keys::Keys;
use platform::region::Country;
use ports::{
    clock::Ticking,
    files::OwnDesk,
    radio_desk::{self, Desk},
};
use rooms::Erased;
use shared::Shared;

oxiflipper_ui::areas! {
    first home: Home = home::Home;
    subghz: Subghz = subghz::Subghz;
}

/// What a job of this area is, for whoever runs it.
struct Todo {
    work: slips::Work,
    permit: Option<Permit>,
}

type Device = Shell<System<InFlash>>;
type Jobs = Runner<Todo, slips::Found, 4>;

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
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    factory: Option<identity::Region>,
    keys: keys::Wires,
}

/// What this takes of the stack is free again before any task runs, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let parts = Parts { shared, card: board.card, factory: board.identity.region, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, factory, keys } = parts;
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let keeper = keeper(card, shared, arena);
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, device, .. } = platform::card::start(tasks, keeper, &Ticking);
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    let country = defmt::unwrap!(cortex_m::singleton!(: Country = Country::new(factory)));
    let kept = Kept { shell: shell(arena), radio: memory(arena), pool, front, device };
    tasks.spawn(defmt::unwrap!(run(shared, arena, keeper, country, keys, kept)));
}

/// What the DMA of the radio and that of the speaker go round in.
struct Memory {
    edges: &'static [[AtomicU32; 512]; 2],
    samples: &'static [AtomicU16; 512],
}

struct Kept {
    shell: &'static mut Device,
    radio: Memory,
    pool: &'static Pool,
    /// For the job in front, and for what the device itself reads.
    front: OwnDesk,
    device: OwnDesk,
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
fn shell(arena: &'static Arena) -> &'static mut Device {
    let mut settings = Settings::new(Language::English, Turn::Landscape);
    settings.lock.after = LockAfter::Never;
    Shell::new_in(place(arena), || System::new(in_flash(arena)), settings)
}

#[inline(never)]
fn memory(arena: &Arena) -> Memory {
    let edges = place(arena).write([const { [const { AtomicU32::new(0) }; 512] }; 2]);
    let samples = place(arena).write([const { AtomicU16::new(0) }; 512]);
    REPORT.samples.store(samples.as_ptr() as u32, Relaxed);
    Memory { edges, samples }
}

#[embassy_executor::task]
async fn run(
    shared: &'static Shared,
    arena: &'static Arena,
    keeper: &'static card::Keeper,
    country: &'static Country,
    keys: keys::Wires,
    kept: Kept,
) {
    let Kept { shell, radio, pool, front, mut device } = kept;
    REPORT.shell.store(size_of_val(shell) as u32, Relaxed);
    REPORT.held.store(size_of::<subghz::Held>() as u32, Relaxed);
    // As the firmware does it at its start.
    radios::rest(&mut *shared.bench.take().await);
    // The file of the region is on the card, and the jobs wait for it.
    loop {
        match keeper.state() {
            State::Ready { .. } => break read_region(&mut device, country).await,
            State::Unread { .. } | State::Released => break,
            State::Empty | State::Starting | State::Formatting => Timer::after_millis(20).await,
        }
    }

    let jobs = Jobs::new();
    let header = defmt::unwrap!(Ask::new("the trial", Pins::pins([Pin::A4, Pin::B3])).lend().ok());
    let header = defmt::unwrap!(header.await.ok());
    let [drops, comes] = [Pin::A4, Pin::B3].map(|pin| {
        let mut pin = defmt::unwrap!(header.pin(pin).ok());
        pin.hear(Pull::Down);
        pin
    });
    let (ended, asked, lent) = (Cell::new(None), Cell::new(None), RefCell::new(None));
    let works =
        Works { shared, arena, country, pool, jobs: &jobs, lent: &lent, ended: &ended, asked: &asked, drops: &drops };
    let interface = Interface { shell, jobs: &jobs, keeper, lent: &lent, ended: &ended, asked: &asked, number: 0 };
    // Each is pinned where it is, because one that moves is there twice.
    let all = pin!(join3(works.run(radio, front), interface.run(Keys::new(keys)), rival(shared, &jobs, &comes)));
    REPORT.all.store(size_of_val(&*all) as u32, Relaxed);
    all.await;
}

async fn read_region(desk: &mut OwnDesk, country: &Country) {
    let mut bytes = [0; 256];
    let read = async {
        let mut files = Files::new(desk.card());
        let mut file = files.open(Folder::new(".int").path(".region_data")?).await?;
        files.read(&mut file, 0, &mut bytes).await
    };
    match read.await {
        Ok(length) => country.take(Ok(Some(&bytes[..length]))),
        Err(Error::NotFound) => country.take(Ok(None)),
        Err(error) => country.take(Err(error)),
    }
}

/// What the works of the area keep, which the shell gets back when the job is over.
type Lent = RefCell<Option<(Place, Erased<()>)>>;

/// The task that does the work of the area.
struct Works<'r> {
    shared: &'static Shared,
    arena: &'static Arena,
    country: &'static Country,
    pool: &'static Pool,
    jobs: &'r Jobs,
    lent: &'r Lent,
    /// How the last one ended, unless it was dropped.
    ended: &'r Cell<Option<Ending>>,
    asked: &'r Cell<Option<Instant>>,
    drops: &'r Loose<'r>,
}

impl Works<'_> {
    #[expect(
        clippy::await_holding_refcell_ref,
        reason = "the shell looks at it before a job begins and after it ended"
    )]
    async fn run(self, radio: Memory, mut desk: OwnDesk) {
        loop {
            let (running, Todo { work: given, permit }) = self.jobs.next().await;
            let work = defmt::unwrap!(given.look::<Subghz>());
            let part = given.part().map_or(0, |part| part.part);
            REPORT.begun.fetch_add(1, Relaxed);
            let (stop, changes) = (running.stop(), running.changes());
            let telling = given.telling::<Subghz>(running.tell());
            let tell = Tell::new(&telling);
            let (mut codes, mut ears) = (ports::codes::Codes::default(), ports::ears::Ears::default());
            let (desk, mut lent) = (&mut desk, self.lent.borrow_mut());
            let ended = {
                let Self { shared, arena, country, pool, .. } = self;
                let (tell, permit, changes) = (&tell, permit.as_ref(), &changes);
                let radio = Desk {
                    shared,
                    rings: signals::Rings::again(radio.edges),
                    samples: radio.samples,
                    law: country.law(),
                    module: None,
                    copies: work.copies(),
                };
                let mut needs = Some((desk, &mut *lent, &mut codes, &mut ears));
                let job = pin!(running.run(&Ticking, async move || {
                    let done = radio_desk::lend(radio, stop, &mut |radio_desk::Lent { radio, .. }| {
                        let (desk, lent, codes, ears) = needs.take()?;
                        let held = lent.as_mut().and_then(|(_, held)| held.held::<Subghz>())?;
                        loader::Doing::in_flash(arena, async move {
                            let tools = subghz::Tools {
                                files: Files::new(desk.card()),
                                clock: &Ticking,
                                radio,
                                gps: &mut NoGps,
                                cipher: &mut NoKeys,
                                codes,
                                ears,
                                random: pool,
                                permit,
                                names: NewNames::START,
                                change: &|| changes.take()?.work.look::<Subghz>().cloned(),
                            };
                            subghz::work(part, work, tools, held, stop, tell).await.into()
                        })
                    })
                    .await;
                    done.unwrap_or_else(|ending| ending)
                }));
                REPORT.job.fetch_max(size_of_val(&*job) as u32, Relaxed);
                let dropped = async {
                    while self.drops.level() == Level::Low {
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
async fn rival(shared: &Shared, jobs: &Jobs, comes: &Loose<'_>) {
    loop {
        while comes.level() == Level::Low {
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
        while comes.level() == Level::High {
            Timer::after_millis(1).await;
        }
    }
}

struct Interface<'r> {
    shell: &'static mut Device,
    jobs: &'r Jobs,
    keeper: &'static card::Keeper,
    lent: &'r Lent,
    ended: &'r Cell<Option<Ending>>,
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
            let (effect, needs) = (order.work.effect(), order.work.needs());
            // It is of an area that closed meanwhile, or there is no room for it.
            let Ok(Order { number, work, permit, place, .. }) = self.shell.whole(order) else { return };
            // The first screens have nothing to do with this test, and find nothing.
            if work.look::<Home>().is_some() {
                let found = work.found::<Home>(home::Found::Row(home::Seen::Count(0)));
                if let Some(found) = found {
                    self.shell.tell(number, Told::Found(found));
                }
                self.shell.tell(number, Told::Over(Ending::Done));
                continue;
            }
            *self.lent.borrow_mut() = self.shell.lend(place).map(|held| (place, held));
            if jobs.start(Job { number, effect, needs, work: Todo { work, permit } }).is_err() {
                self.shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy)));
            }
        }
    }

    fn follow_job(&mut self) {
        if let Some(number) = self.jobs.front() {
            let change = self.shell.change(number).map(|order| self.shell.whole(order));
            if let Some(Ok(Order { work, permit, .. })) = change {
                self.jobs.change(number, Todo { work, permit });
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
                News::Fact(found) => Told::Found(found),
                News::Progress(Progress { done, total }) => Told::Progress { done, total },
                News::Ended(end) => {
                    if let Some((place, held)) = self.lent.borrow_mut().take() {
                        self.shell.give_back(place, held);
                    }
                    Told::Over(self.ending(end))
                }
            };
            self.shell.tell(number, told);
        }
    }

    fn ending(&self, End { why, .. }: End) -> Ending {
        let (code, ending) = match (why, self.ended.take()) {
            (Some(Why::Link(code)), _) | (_, Some(Ending::Failed(code))) => (100 + code as u32, Ending::Failed(code)),
            (None, Some(Ending::Done)) => (1, Ending::Done),
            (Some(_), Some(Ending::Done)) => (2, Ending::Done),
            (Some(_), _) => (3, Ending::Stopped),
            // Nobody asked it to, so whoever waits for it hears that it went wrong.
            (None, _) => (3, Ending::Failed(ProblemCode::Failed)),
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
        State::Starting | State::Formatting => SdCard::Reading,
        State::Ready { .. } => SdCard::Ready { serial: 1, has_trash: false },
        State::Unread { step, .. } => SdCard::Bad(match step {
            Step::Start => BadCard::Start,
            Step::Read => BadCard::Read,
            Step::FileSystem => BadCard::FileSystem,
        }),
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
