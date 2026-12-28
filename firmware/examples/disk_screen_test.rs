// SPDX-License-Identifier: GPL-3.0-only

//! The area of files with its screens, its keys and its jobs, over the port that lends a disk. scripts/usb-test/screen.py
//! presses the keys in the emulator, and is the computer at the cable. What the screen says it finds in the memory.
//!
//! The jobs begin as on the device: one in front, and one that goes on beside whatever the person does. The names of three
//! files say what becomes of them, because nothing at the cable can: see [`NAMES`].
//!
//! It formats a card that has no file system, so it must not run on a device whose card somebody needs.

#![allow(dead_code, reason = "the board needs every driver, and few of them have a job here")]
#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    fmt::Write as _,
    mem::MaybeUninit,
    ptr::{addr_of, addr_of_mut},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use heapless::String;
use oxiflipper_app::{Job, Needs, News, Runners, Tell, Why};
use oxiflipper_area_files::{self as area, Lends, Worker};
use oxiflipper_card::Seen;
use oxiflipper_parts::{
    charger::{self, ADDRESS, STATE},
    identity::Panel,
    keys::Contacts,
};
use oxiflipper_ports::{Files as OnCard, Folder, ImageSlot, Path};
use oxiflipper_protocol::oxi::{DiskLend, JobFound, ProblemCode, Request, ScreenContent};
use oxiflipper_ui::{
    App as _, Area as _, BadCard, Ending, Order, Permit, Place, SdCard, Settings, Shell, Ticket, Told, Work as _,
    settings::LockAfter,
};
use oxiflipper_usb::{By, Gone, User};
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
    pub mod cable;
    pub mod card;
    pub mod condition;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    pub mod disk;
    pub mod files;
}
#[path = "../src/power.rs"]
mod power;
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
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/slips.rs"]
mod slips;
#[path = "../src/speaker.rs"]
mod speaker;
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

mod made {
    #![allow(dead_code, reason = "nothing here opens a part")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use arena::Arena;
use board::Board;
use keys::Keys;
use placed::Placed;
use platform::{
    cable::{Guest, Role, Stage, Users},
    condition,
};
use ports::{clock::Ticking, disk::DiskRole, files::OwnDesk};
use rooms::{Erased, Rooms, Shelves};
use shared::Shared;
use usb::Serial;

// As the catalog, which has all of them: those that are only begun do not fit on the device together.
oxiflipper_ui::areas! {
    first home: Home = oxiflipper_area_home::Home;
    files: Files = area::Files;
}

type Screens = Shell<System<Rooms>>;

const NAME: Option<&str> = Some("usbmom-1");
const FOLDER: Folder = Folder::new("disks");
/// The job of the first is dropped where it is, a moment after the computer has the disk. The cable of the second one is
/// taken then, by something else that the person wants. The third is no disk.
const NAMES: [&str; 3] = ["Dropped.img", "Taken.img", "Note.img"];
const DROPPED: usize = 0;
const TAKEN: usize = 1;
const NOTE: usize = 2;
/// That moment.
const LATER: Duration = Duration::from_secs(2);
/// One job goes on beside the screen here.
const SIDES: usize = 1;

/// What screen.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Both count what was written. While they differ, somebody writes.
    begun: AtomicU32,
    whole: AtomicU32,
    /// How large the future of each job is: that of the one in front, and that of the one beside it.
    futures: [AtomicU32; 2],
    /// How much of the arena is free, and where the stack is.
    arena: AtomicU32,
    stack: [AtomicU32; 2],
    length: AtomicU32,
    said: [u8; 600],
}

static mut REPORT: Report = Report {
    mark: *b"oxi disk screen\0",
    begun: AtomicU32::new(0),
    whole: AtomicU32::new(0),
    futures: [const { AtomicU32::new(0) }; 2],
    arena: AtomicU32::new(0),
    stack: [const { AtomicU32::new(0) }; 2],
    length: AtomicU32::new(0),
    said: [0; 600],
};

unsafe extern "C" {
    // Only their addresses mean something.
    static _stack_start: u32;
    static _stack_end: u32;
}

/// What `cortex-m-rt` leaves where nobody was.
const PAINT: u32 = 0xCCCC_CCCC;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// What a job needs of its order.
struct Task {
    work: slips::Work,
    permit: Option<Permit>,
    /// What the area keeps for the one in front, until it is over.
    held: Option<OfArea>,
}

type OfArea = (Place, Erased<()>);

type Jobs = Runners<Task, slips::Found, 4, SIDES>;

/// What all of it shares.
struct Bench {
    users: Users,
    jobs: Jobs,
    /// How the last job of each ended: the one in front, and the one beside it.
    endings: [Cell<Option<Ending>>; 1 + SIDES],
    /// What the last one in front had of its area, on the way back.
    held: Cell<Option<OfArea>>,
    /// A program wants the disk, this long from now.
    asks: Signal<NoopRawMutex, Duration>,
    /// What it heard.
    heard: RefCell<String<48>>,
}

struct CommandLine(&'static Bench);

type OwnDisk = RefCell<oxiflipper_usb::Lender<'static, &'static dyn Role>>;

// SAFETY: `main` gives them away and only waits then, so just the tasks have the arena, which are all of one executor.
unsafe impl Send for Parts {}

struct Parts {
    arena: &'static Arena,
    shell: &'static mut Screens,
    shared: &'static Shared,
    keeper: &'static card::Keeper,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
}

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let arena: &Arena = defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())));
    // Its first moment takes nearly all of the stack, so nobody else has anything on it yet.
    let shell = shell(arena);
    paint();
    start(arena, shell);
    loop {
        asm::wfi();
    }
}

/// What is free of the stack looks unused again, so that screen.py finds what the rest takes and not only the shell.
#[inline(never)]
fn paint() {
    // Room for this function itself.
    let end = cortex_m::register::msp::read() - 256;
    let mut at = (&raw const _stack_end).addr() as u32;
    while at < end {
        // SAFETY: it is between the end of the stack and what `main` has on it, and no interrupt runs yet.
        unsafe { (at as *mut u32).write_volatile(PAINT) };
        at += 4;
    }
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start(arena: &'static Arena, shell: &'static mut Screens) {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    let keeper: &card::Keeper = defmt::unwrap!(singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    let parts =
        Parts { arena, shell, shared, keeper, display: board.display, panel: board.identity.panel, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    let Parts { arena, shell, shared, keeper, display, panel, keys } = parts;
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let bench = bench(arena);
    let usual: &CommandLine = defmt::unwrap!(singleton!(: CommandLine = CommandLine(bench)));
    // One role, and one port on it that all the jobs share.
    let role: &DiskRole = defmt::unwrap!(singleton!(: DiskRole = DiskRole::new(keeper, NAME)));
    let disk: &OwnDisk = defmt::unwrap!(singleton!(: OwnDisk = RefCell::new(role.port(&bench.users))));

    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let mut desks = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(platform::cable::run(&bench.users, &shared.cable, arena, usual)));
    tasks.spawn(defmt::unwrap!(look_at_the_cable(bench, shared)));

    if keeper.files().await.system().is_none() {
        defmt::unwrap!(keeper.format(&mut |_| {}).await.ok());
    }
    prepare(&mut desks.device).await;
    tasks.spawn(defmt::unwrap!(work_in_front(bench, desks.front, disk, arena)));
    tasks.spawn(defmt::unwrap!(work_beside(bench, disk)));
    tasks.spawn(defmt::unwrap!(take_the_cable(bench, usual)));
    tasks.spawn(defmt::unwrap!(interface(bench, keeper, shared, arena, shell, (display, panel, keys))));
}

#[inline(never)]
fn bench(arena: &'static Arena) -> &'static Bench {
    kept(arena).write(Bench {
        users: Users::new(),
        jobs: Jobs::new(),
        endings: [const { Cell::new(None) }; 1 + SIDES],
        held: Cell::new(None),
        asks: Signal::new(),
        heard: RefCell::new(String::new()),
    })
}

fn path(name: &str) -> Path<'_> {
    defmt::unwrap!(FOLDER.path(name).ok())
}

async fn prepare(desk: &mut OwnDesk) {
    let mut files = OnCard::new(desk.card());
    for (number, name) in NAMES.into_iter().enumerate() {
        if number != NOTE {
            defmt::unwrap!(files.create_image(path(name), 1 << 20, number as u32).await.ok());
            continue;
        }
        let mut saving = defmt::unwrap!(files.save(path(name)).await.ok());
        defmt::unwrap!(saving.write(b"a note").await.ok());
        defmt::unwrap!(saving.finish().await.ok());
    }
}

#[embassy_executor::task]
async fn look_at_the_cable(bench: &'static Bench, shared: &'static Shared) {
    loop {
        if let Ok(state) = shared.bus.read(ADDRESS, STATE).await {
            bench.users.plugged(charger::State::read(state).has_cable());
        }
        select(Timer::after_secs(1), bench.users.doubted()).await;
    }
}

/// The person wants the cable for something else, while the computer has [the second of these](NAMES).
#[embassy_executor::task]
async fn take_the_cable(bench: &'static Bench, other: &'static CommandLine) {
    loop {
        Timer::after_millis(100).await;
        let look = bench.users.look();
        if look.is_seen && matches!(look.user, Some(User::Job(name)) if name.as_str() == NAMES[TAKEN]) {
            Timer::after(LATER).await;
            let claim = bench.users.claim("Keyboard", By::Person, other);
            Timer::after(LATER).await;
            drop(claim);
        }
    }
}

impl Role for CommandLine {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || {
            usb::command_line(stage, NAME, async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                let _: Result<(), Gone> = answer(self.0, port, guest).await;
            })
        })
    }
}

/// A program, which wants the disk now, over the cable that it speaks through, or later, when it left that.
async fn answer(bench: &Bench, port: &mut Serial<'_>, guest: &Guest<'_>) -> Result<(), Gone> {
    guest.is_called("Agent");
    let mut packet = [0; 64];
    loop {
        let length = port.reader.read(&mut packet).await?;
        match &packet[..length] {
            b"now" => bench.asks.signal(Duration::from_ticks(0)),
            b"later" => bench.asks.signal(LATER),
            _ => {
                let heard = bench.heard.borrow().clone();
                port.writer.write(heard.as_bytes()).await?;
                continue;
            }
        }
        port.writer.write(b"yes").await?;
    }
}

/// What stays for good, and is too large for the memory of what is always there.
#[expect(clippy::mut_from_ref, reason = "each call has a block of its own")]
fn kept<T>(arena: &'static Arena) -> &'static mut MaybeUninit<T> {
    let block = defmt::unwrap!(arena.block(Layout::new::<T>()));
    let place = block.start().cast::<MaybeUninit<T>>();
    core::mem::forget(block);
    // SAFETY: the block is as large as this, lies as it has to, and is nobody else's for good.
    unsafe { &mut *place.as_ptr() }
}

/// The job in front is too large for the memory of what is always there.
#[embassy_executor::task]
async fn work_in_front(bench: &'static Bench, desk: OwnDesk, disk: &'static OwnDisk, arena: &'static Arena) {
    defmt::unwrap!(Placed::new(arena, || in_front(bench, desk, disk))).await;
}

async fn in_front(bench: &Bench, mut desk: OwnDesk, disk: &OwnDisk) {
    let (card, images) = (desk.card(), ImageSlot::new());
    loop {
        let (running, task) = bench.jobs.next().await;
        let Some((place, mut lent)) = task.held else { defmt::panic!("it is of the files") };
        let held = defmt::unwrap!(lent.held::<Files>());
        let telling = task.work.telling::<Files>(running.tell());
        let tell = Tell::new(&telling);
        let (clock, stop, tell) = (&Ticking, running.stop(), &tell);
        let worker = Worker { card, images: Some(&images), clock, stop, tell };
        let lends = Lends { clock, stop, tell, disk };
        let (work, permit) = (defmt::unwrap!(task.work.look::<Files>()), task.permit.as_ref());
        let part = task.work.part().map_or(0, |part| part.part);
        let does = async {
            match (work, part) {
                (area::Work::Lend { .. }, _) => lends.run(work, permit).await,
                (_, 0) => worker.look(work, held).await,
                (_, 1) => worker.run_errand(work, held, permit).await,
                _ => worker.run_job(work, permit).await,
            }
        };
        let ending = running.run(&Ticking, || noted(0, does)).await;
        bench.held.set(Some((place, lent)));
        bench.endings[0].set(ending);
    }
}

#[embassy_executor::task]
async fn work_beside(bench: &'static Bench, disk: &'static OwnDisk) {
    loop {
        let (running, task) = bench.jobs.next_beside(0).await;
        // Whatever goes on there lasts.
        let slips::Work::Lasts(what) = &task.work else { defmt::panic!("it is a disk") };
        let work = defmt::unwrap!(Files::work_of(what));
        let telling = task.work.telling::<Files>(running.tell());
        let tell = Tell::new(&telling);
        let lends = Lends { clock: &Ticking, stop: running.stop(), tell: &tell, disk };
        let is_dropped = matches!(&work, area::Work::Lend { path, .. } if path.as_str().ends_with(NAMES[DROPPED]));
        let does = async || {
            let drops = async {
                while !is_dropped || !bench.users.look().is_seen {
                    Timer::after_millis(100).await;
                }
                Timer::after(LATER).await;
            };
            match select(noted(1, lends.run(&work, task.permit.as_ref())), drops).await {
                Either::First(ending) => ending,
                Either::Second(()) => Ending::Stopped,
            }
        };
        let ending = running.run(&Ticking, does).await;
        bench.endings[1].set(ending);
    }
}

/// Writes down how large the future of a job is.
fn noted<F: Future>(seat: usize, future: F) -> F {
    // SAFETY: only the text in it is ever borrowed as something that changes.
    unsafe { &*addr_of!(REPORT.futures[seat]) }.store(size_of::<F>() as u32, Relaxed);
    future
}

#[embassy_executor::task]
async fn interface(
    bench: &'static Bench,
    keeper: &'static card::Keeper,
    shared: &'static Shared,
    arena: &'static Arena,
    shell: &'static mut Screens,
    wires: (display::Wires, Panel, keys::Wires),
) {
    let (display, panel, keys) = wires;
    display::start(display, &shared.display_and_card, panel);
    let (keys, mut contacts) = (Keys::new(keys), Contacts::default());
    let mut listener = defmt::unwrap!(keeper.listen());
    // It comes from home to the files of this card, so it has to know the card first.
    loop {
        let card = card_of(listener.next().await);
        shell.sd_card(card);
        if matches!(card, SdCard::Ready { .. }) {
            break;
        }
    }
    open(shell);
    let mut wishes = Wishes { jobs: 0, beside: None, program: None, asks_at: None };
    let mut next = Instant::now();
    loop {
        match select3(bench.jobs.news(), listener.next(), Timer::at(next)).await {
            Either3::First((number, news)) => {
                let seat = usize::from(wishes.beside == Some(number));
                tell(bench, shell, number, news, seat);
            }
            Either3::Second(seen) => shell.sd_card(card_of(seen)),
            Either3::Third(()) => next = Instant::now() + Duration::from_millis(10),
        }
        let now = millis();
        match contacts.read(keys.closed()) {
            Some((key, true)) => shell.down(key, now),
            Some((key, false)) => shell.up(key, now),
            None => shell.tick(now),
        }
        shell.condition = Some(condition::now(&shell.settings.clock));

        for number in [bench.jobs.front(), bench.jobs.beside(0)].into_iter().flatten() {
            if !shell.wants(number) {
                bench.jobs.stop(number, Why::Person);
            }
        }
        wishes.follow(bench, shell);
        if shell.is_due()
            && let Some(picture) = shell.picture()
        {
            display::show(picture).await;
        }
        write_down(bench, shell, arena);
    }
}

fn card_of(seen: Seen) -> SdCard {
    match seen {
        Seen::Missing => SdCard::Missing,
        Seen::Reading => SdCard::Reading,
        Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
        Seen::Bad(_) => SdCard::Bad(BadCard::Read),
    }
}

/// What begins next.
struct Wishes {
    jobs: u32,
    /// The last job that went on beside the screen.
    beside: Option<u32>,
    /// The job of the program, and when it wants the next one.
    program: Option<u32>,
    asks_at: Option<Instant>,
}

impl Wishes {
    // The work is large, and the task would need the room for it on the stack each time that it runs.
    #[inline(never)]
    fn follow(&mut self, bench: &Bench, shell: &mut Screens) {
        if let Some(wait) = bench.asks.try_take() {
            self.asks_at = Some(Instant::now() + wait);
        }
        if bench.jobs.front().is_none() {
            if self.asks_at.is_some_and(|at| Instant::now() >= at) {
                self.ask(bench, shell);
            } else if let Some(order) = shell.order(|_| Some(self.jobs + 1)) {
                self.jobs += 1;
                in_the_front(bench, shell, order);
            }
        }
        if bench.jobs.beside(0).is_none()
            && let Some(order) = shell.order_beside(|_, _| Some(self.jobs + 1))
        {
            self.jobs += 1;
            self.beside = Some(self.jobs);
            let job = defmt::unwrap!(job(shell, order, None).ok());
            defmt::unwrap!(bench.jobs.start_beside(0, job).ok());
        }
        if self.program.is_some()
            && let JobFound::DiskLend(found) = shell.app().found()
        {
            hears(bench, format_args!("{:?} {}", found.state, found.user));
        }
    }

    #[inline(never)]
    fn ask(&mut self, bench: &Bench, shell: &mut Screens) {
        self.jobs += 1;
        (self.asks_at, self.program) = (None, None);
        let request = Request::DiskLend(DiskLend { path: "/ext/disks/Taken.img", read_only: true });
        match shell.ask(self.jobs, &request, None) {
            Ok(order) => {
                self.program = Some(self.jobs);
                in_the_front(bench, shell, order);
            }
            Err(code) => hears(bench, format_args!("{code:?}")),
        }
    }
}

fn tell(bench: &Bench, shell: &mut Screens, number: u32, news: News<slips::Found>, seat: usize) {
    let told = match news {
        News::Fact(found) => Told::Found(found),
        News::Progress(at) => Told::Progress { done: at.done, total: at.total },
        // One that was dropped, or never began, was stopped.
        News::Ended(_) => {
            if seat == 0
                && let Some((place, held)) = bench.held.take()
            {
                shell.give_back(place, held);
            }
            Told::Over(bench.endings[seat].take().unwrap_or(Ending::Stopped))
        }
    };
    shell.tell(number, told);
}

fn hears(bench: &Bench, what: core::fmt::Arguments<'_>) {
    let mut heard = bench.heard.borrow_mut();
    heard.clear();
    let _: core::fmt::Result = heard.write_fmt(what);
}

/// What the first screen looks for is not here.
fn in_the_front(bench: &Bench, shell: &mut Screens, order: Order<Ticket>) {
    let (number, place) = (order.number, order.place);
    let held = shell.lend(place).map(|held| (place, held));
    match job(shell, order, held) {
        Ok(job) => defmt::unwrap!(bench.jobs.start(job).ok()),
        Err(ending) => _ = shell.tell(number, Told::Over(ending)),
    }
}

fn job(shell: &mut Screens, order: Order<Ticket>, held: Option<OfArea>) -> Result<Job<Task>, Ending> {
    let effect = order.work.effect();
    let Order { number, work, permit, .. } = shell.whole(order)?;
    if work.look::<Home>().is_some() {
        return Err(Ending::Failed(ProblemCode::Unsupported));
    }
    Ok(Job { number, effect, needs: Needs::NOTHING, work: Task { work, permit, held } })
}

#[inline(never)]
fn shell(arena: &'static Arena) -> &'static mut Screens {
    let mut settings = Settings::default();
    settings.lock.after = LockAfter::Never;
    Shell::new_in(kept(arena), || System::new(Rooms(Shelves::start(arena, &made::MANIFEST))), settings)
}

#[inline(never)]
fn open(shell: &mut Screens) {
    shell.tick(millis());
    shell.favorites.fill(core::iter::empty());
    defmt::unwrap!(shell.open("files", None).ok());
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}

/// The name of the screen, what the program heard, the row that is selected, and every line.
fn write_down(bench: &Bench, shell: &mut Screens, arena: &Arena) {
    static AT: AtomicU32 = AtomicU32::new(0);
    // Nobody reads faster.
    if millis().wrapping_sub(AT.load(Relaxed)) < 50 {
        return;
    }
    AT.store(millis(), Relaxed);
    // SAFETY: only this has the text, and it is called by one task.
    let (report, said) = unsafe { (&*addr_of!(REPORT), &mut *addr_of_mut!(REPORT.said)) };
    report.begun.fetch_add(1, Relaxed);
    let mut pen = Pen { said, length: 0 };
    // It gives a few rows at a time.
    let (mut first, mut is_whole) = (0, false);
    while !is_whole {
        shell.look(first).lend(|screen| {
            if first == 0 {
                let _: core::fmt::Result = writeln!(pen, "{}\n{}", screen.name, bench.heard.borrow());
            }
            is_whole = true;
            match screen.content {
                ScreenContent::Rows(rows) => {
                    let count = rows.count as usize;
                    for row in rows.rows {
                        let words = row.text.map_or("", |text| text.text);
                        let mark = if row.is_selected { ">" } else { " " };
                        let _: core::fmt::Result = writeln!(pen, "{mark}{words}|{}", row.value);
                        first += 1;
                        is_whole = first >= count;
                    }
                }
                ScreenContent::Lines(lines) => {
                    for line in lines.lines {
                        let _: core::fmt::Result = writeln!(pen, "{}", line.text);
                    }
                }
                ScreenContent::Unknown => {}
            }
        });
    }
    report.length.store(pen.length as u32, Relaxed);
    report.arena.store(arena.free() as u32, Relaxed);
    report.stack[0].store((&raw const _stack_end).addr() as u32, Relaxed);
    report.stack[1].store((&raw const _stack_start).addr() as u32, Relaxed);
    report.whole.fetch_add(1, Relaxed);
}

/// What does not fit is left out.
struct Pen<'a> {
    said: &'a mut [u8],
    length: usize,
}

impl core::fmt::Write for Pen<'_> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let room = &mut self.said[self.length..];
        let length = text.len().min(room.len());
        room[..length].copy_from_slice(&text.as_bytes()[..length]);
        self.length += length;
        Ok(())
    }
}
