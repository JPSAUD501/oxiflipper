// SPDX-License-Identifier: GPL-3.0-only

//! Puts the cage on trial: our apps from their packages, and one that tries every way out. `cargo apps --example app_test`
//! builds it, and scripts/app-test/run.py runs it in the emulator.
//!
//! The packages are in flash, and the card that an app has its files on is one in memory.
//!
//! First it crashes in every way that has to do with an app or with the arena, and each start looks at what the one before
//! left. services_test.rs has the crashes that have not.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    fmt::Write as _,
    future::Future,
    hint::black_box,
    mem::MaybeUninit,
    ptr::{addr_of_mut, read_volatile},
};

use arena::Arena;
use cage::{Cage, Seat};
use cortex_m::{asm, peripheral::MPU};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri, interrupt,
    interrupt::{InterruptExt, Priority},
    pac::{self, bdma::vals},
    peripherals::{IWDG, TIM1},
    rcc,
};
use embassy_time::{Duration, Instant, Timer};
use memory_card::MemoryCard;
use oxiflipper_barcode::Barcode;
use oxiflipper_calls::{Answer, Did, Event, LONGEST_CARD};
use oxiflipper_counter::Counter;
use oxiflipper_design::{Canvas, Frame, Key, Line, Moment, Touch, Turn, View};
use oxiflipper_kit::{
    self as kit, Answer as Known, App, Battery, Block, Clock, Crypt, DateTime, Deed, Entry, Files, Glow, Hours,
    Language, LogLevel, Naming, NoHardware, NoKey, NoRandom, Note, Order, Over, Random, Rgb, Sound, Space, Trouble,
    Units, With, bluetooth::Name,
};
use oxiflipper_ports::{Card, Desk, Files as CardFiles, Folder, Missed, Sheet, Slot, serve};
use oxiflipper_qrcode::QrCode;
use oxiflipper_sandbox::{Checked, End, Fault, Guest, Home, Now, Refusal, Screen, Slots, Source, Window, apart, load};
use oxiflipper_services::record::{self, Cause, Last};
use oxiflipper_storage::{Error, Storage};
use oxiflipper_tetris::Tetris;
use report::Findings;
use ticking::Ticking;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod arena;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/crash.rs"]
#[allow(dead_code, unfulfilled_lint_expectations, reason = "the crashes are not told in the log here")]
mod crash;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody needs a clock here")]
mod held;
#[path = "../src/log.rs"]
#[expect(dead_code, reason = "nobody reads it here")]
mod log;
#[path = "trial/memory_card.rs"]
mod memory_card;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody asks who has it here")]
mod semaphore;
#[path = "../src/sleep.rs"]
#[allow(dead_code, unfulfilled_lint_expectations, reason = "this needs only the sleep itself")]
mod sleep;
#[path = "../src/stand.rs"]
mod stand;
#[path = "trial/app.rs"]
mod talk;
#[path = "../src/ports/clock.rs"]
mod ticking;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/watch.rs"]
#[expect(dead_code, reason = "it only watches a task that hangs")]
mod watch;

/// There is no date here that could be too old after a sleep.
mod calendar {
    use oxiflipper_services::calendar::{Stamp, at};

    pub fn slept() {}

    pub fn now() -> Stamp {
        at(0)
    }
}

/// Nobody presses a key here.
mod restart {
    pub fn after_a_crash() -> ! {
        cortex_m::peripheral::SCB::sys_reset()
    }
}

mod made {
    include!(concat!(env!("OUT_DIR"), "/packages.rs"));
}

/// The folder of every app here.
const HOME: &str = "trial";
/// The one file that there is, whatever app it is for.
const FILE: &str = "Book";
const BOOK: &str = "Filetype: Barcode\nVersion: 1\nType: EAN-13\nData: 9780306406157\n";
const LINK: &str = "Filetype: QRCode\nVersion: 0\nMessage: https://flipperzero.one\n";
/// What both hear of the time of day.
const NAME: &str = "Flipper";
const CLOCK: Clock =
    Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };
/// Where the numbers of both an app here and its twin in a package start.
const RANDOM: u32 = 2026;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (peripherals, _) = clock::start();
    time::start(peripherals.LPTIM1, watch::look);
    // SAFETY: nobody else here has them.
    let mut core = unsafe { cortex_m::Peripherals::steal() };
    crash::protect(&mut core.MPU);
    crash::look_back();
    let seat = cage::start(&mut core.SCB, core.MPU);
    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(run(seat, peripherals.IWDG, peripherals.TIM1)));
    loop {
        cage::run_next();
        sleep::rest(&mut core.SCB, cage::is_wanted);
    }
}

#[embassy_executor::task]
async fn run(mut seat: Seat, watchdog: Peri<'static, IWDG>, timer: Peri<'static, TIM1>) {
    // Each part is in calls of its own: what all of them keep on the stack is more than there is.
    let mut found = Findings;
    let arena = defmt::unwrap!(Arena::take());
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let desk: &'static Desk = defmt::unwrap!(cortex_m::singleton!(: Desk = Desk::new()));
    tasks.spawn(defmt::unwrap!(answer(desk)));
    let card: &dyn Card = desk;
    defmt::unwrap!(Slot::new(card).mount().await.ok());
    let (screen, window) = before_all();
    let mut place = Place { arena: &arena, seat: &mut seat, card, screen, window, text: None };
    // SAFETY: nobody else has it, this runs once, and any bits are good numbers.
    let kept = unsafe { (*addr_of_mut!(KEPT)).assume_init_mut() };
    if let Some(next) = kept.look_back() {
        apart(|| next.happen(&mut place, watchdog, timer)).await;
    }
    for (crash, is_right) in Crash::ALL.into_iter().zip(kept.were_right) {
        found.is(crash.name(), is_right != 0);
    }
    found.check("starts that nobody asked for", kept.starts - Crash::ALL.len() as u32 - 1, 0);
    if kept.starts as usize > Crash::ALL.len() + 1 {
        return found.end();
    }
    let all = arena.free();
    let whole = defmt::unwrap!(Layout::from_size_align(all, 8).ok());
    defmt::unwrap!(arena.block(whole)).bytes().fill(0xA5);

    let keys = [Key::Left, Key::Up, Key::Right, Key::Down, Key::Down];
    let play = |at: usize| match at % 3 {
        0 => Event::Touch { touch: Touch::Press(keys[at / 3 % keys.len()]), is_ok: false },
        1 => Event::Touch { touch: Touch::Release(keys[at / 3 % keys.len()]), is_ok: false },
        _ => Event::Wake,
    };
    apart(|| place.compare::<Tetris>(&mut found, "a game of Tetris, step by step", 100, play)).await;
    let count = |at: usize| Event::Touch { touch: Touch::Press(keys[at % keys.len()]), is_ok: false };
    apart(|| place.compare::<Counter>(&mut found, "Counter, key by key", 12, count)).await;
    // The person chooses a file, and looks at what is in it.
    let show = |at: usize| match at {
        0 => OK,
        1 => Event::Answered(Answer::File(FILE)),
        2 => Event::Touch { touch: Touch::Press(Key::Right), is_ok: false },
        _ => Event::Touch { touch: Touch::Press(Key::Down), is_ok: false },
    };
    apart(|| place.compare::<QrCode>(&mut found, "QR code opens a file and shows it", 4, show)).await;
    apart(|| place.compare::<Barcode>(&mut found, "Barcode opens a file and shows it", 2, show)).await;
    found.check("bytes free after all four", arena.free() as u32, all as u32);

    refuse(&arena, &mut found);
    apart(|| attack(&mut place, &mut found)).await;
    apart(|| hold(&mut place, &mut found)).await;
    apart(|| place.compare::<Tetris>(&mut found, "Tetris after all of that", 30, play)).await;
    found.check("bytes free at the end", arena.free() as u32, all as u32);
    found.is("they are in one piece", arena.block(whole).is_some());
    found.end();
}

/// Apart, because each of the two is on the stack once before it is where it stays.
#[inline(never)]
fn before_all() -> (&'static Screen, &'static Window) {
    let screen = defmt::unwrap!(cortex_m::singleton!(: Screen = Screen::new()));
    let window = defmt::unwrap!(cortex_m::singleton!(: Window = Window::shut()));
    (screen, window)
}

/// Answers for the card, which is empty at each start.
#[embassy_executor::task]
async fn answer(desk: &'static Desk) {
    let sheet = defmt::unwrap!(cortex_m::singleton!(: Sheet = Sheet::new()));
    let storage = defmt::unwrap!(
        cortex_m::singleton!(: RefCell<Storage<MemoryCard>> = RefCell::new(Storage::new(MemoryCard::new())))
    );
    defmt::unwrap!(storage.get_mut().format("TRIAL", 1, &mut |_| {}).await.ok());
    serve(async || storage.borrow_mut(), &[desk], sheet, &Ticking).await;
}

/// What outlives the crashes.
struct Kept {
    mark: [u32; 2],
    starts: u32,
    /// Whether each left the right record.
    were_right: [u32; Crash::ALL.len()],
}

#[unsafe(link_section = ".uninit.kept")]
static mut KEPT: MaybeUninit<Kept> = MaybeUninit::uninit();

impl Kept {
    /// Looks at what the crash before this start left, and says which one comes next.
    fn look_back(&mut self) -> Option<Crash> {
        const MARK: [u32; 2] = [u32::from_le_bytes(*b"app "), u32::from_le_bytes(*b"test")];
        if self.mark != MARK {
            *self = Self { mark: MARK, starts: 0, were_right: [0; _] };
        }
        let start = self.starts as usize;
        self.starts += 1;
        if let Some(before) = start.checked_sub(1)
            && let (Some(crash), Some(place)) = (Crash::ALL.get(before), self.were_right.get_mut(before))
        {
            *place = crash.is_told_right().into();
        }
        Crash::ALL.get(start).copied()
    }
}

#[derive(Clone, Copy)]
enum Crash {
    Alone,
    BesideAnApp,
    OverAnApp,
    HangBesideAnApp,
    WhileASignalIsHeard,
}

impl Crash {
    const ALL: [Self; 5] =
        [Self::Alone, Self::BesideAnApp, Self::OverAnApp, Self::HangBesideAnApp, Self::WhileASignalIsHeard];

    const fn name(self) -> &'static str {
        match self {
            Self::Alone => "a fault of ours is told",
            Self::BesideAnApp => "  while an app is open",
            Self::OverAnApp => "  while an app runs",
            Self::HangBesideAnApp => "a hang is told while an app is open",
            Self::WhileASignalIsHeard => "a fault is told while DMA writes over the arena",
        }
    }

    /// It never comes back, or the crash is told as wrong.
    async fn happen(self, place: &mut Place<'_>, watchdog: Peri<'static, IWDG>, timer: Peri<'static, TIM1>) {
        match self {
            Self::Alone => go_wrong(),
            Self::BesideAnApp => {
                let mut guest = place.open("counter", BOOK).await;
                let _ = talk::tell(&mut guest, Event::Open { file: None, random: 0 }, at(0), |_| ()).await;
                go_wrong();
            }
            Self::OverAnApp => {
                let mut guest = place.open("hostile", BOOK).await;
                let _ = talk::tell(&mut guest, Event::Open { file: Some("/loop"), random: 0 }, at(0), |_| ()).await;
                let others = async {
                    Timer::after_millis(30).await;
                    go_wrong();
                };
                select(talk::tell(&mut guest, OK, at(20), |_| ()), others).await;
            }
            Self::HangBesideAnApp => {
                let mut guest = place.open("counter", BOOK).await;
                let _ = talk::tell(&mut guest, Event::Open { file: None, random: 0 }, at(0), |_| ()).await;
                close_the_end();
                watch::start(watchdog);
                hang();
            }
            Self::WhileASignalIsHeard => {
                let ring = write_over_the_end(timer);
                // It went round a few times, or this would prove nothing.
                asm::delay(64_000);
                // SAFETY: it is in the arena, which has nothing else here.
                if unsafe { read_volatile(ring) } == NOISE {
                    go_wrong();
                }
            }
        }
    }

    fn is_told_right(self) -> bool {
        let (Some(Last::Crash), Some((record, _))) = (crash::last(), crash::waiting()) else { return false };
        let wrong = Cause::Fault(record::Fault { status: 0x82, address: Some(NOWHERE) });
        let (cause, place) = match self {
            Self::HangBesideAnApp => (Cause::Hang, hang as fn() as usize),
            _ => (wrong, go_wrong as fn() as usize),
        };
        // Neither of the two is longer than that.
        let place = place as u32 & !1..(place as u32 & !1) + 32;
        record.cause() == cause && place.contains(&record.at()) && record.callers().1 > 0
    }
}

/// Near the null pointer.
const NOWHERE: u32 = 0x10;

#[inline(never)]
fn go_wrong() {
    // SAFETY: it is not. That is what this is for.
    let _ = black_box(unsafe { read_volatile(black_box(NOWHERE) as *const u32) });
}

#[inline(never)]
fn hang() {
    loop {
        asm::nop();
    }
}

unsafe extern "C" {
    static mut _arena_end: u32;
}

/// Makes the last 4 KB of the arena what the code of an app is there: nobody writes it, not even the firmware.
fn close_the_end() {
    const SIZE: u32 = 4096;
    const VALID: u32 = 1 << 4;
    const READ_AND_RUN: u32 = 0b110 << 24 | 0b110 << 16;
    // SAFETY: only what crashes here uses that memory. The app that is open is at the other end, and does not run.
    unsafe {
        let protection = &*MPU::PTR;
        protection.rbar.write(((&raw const _arena_end).addr() as u32 - SIZE) | VALID | 5);
        protection.rasr.write(READ_AND_RUN | (SIZE.ilog2() - 1) << 1 | 1);
    }
    asm::dsb();
    asm::isb();
}

/// No number of a record looks like this.
const NOISE: u32 = 0x5a5a_a5a5;

/// Writes over the last 512 bytes of the arena, again and again, as a ring with a signal that never ends would.
fn write_over_the_end(_timer: Peri<'static, TIM1>) -> *const u32 {
    const PLACES: usize = 128;
    const TIM1_UP: u8 = 25;
    static SOURCE: u32 = NOISE;
    let ring = (&raw mut _arena_end).wrapping_sub(PLACES);
    // The requests of the second controller come after the seven of the first one.
    pac::DMAMUX1.ccr(7).write(|w| w.set_dmareq_id(TIM1_UP));
    let channel = pac::DMA2.ch(0);
    channel.par().write_value((&raw const SOURCE).addr() as u32);
    channel.mar().write_value(ring.addr() as u32);
    channel.ndtr().write(|w| w.set_ndt(PLACES as u32));
    channel.cr().write(|w| {
        w.set_dir(vals::Dir::FromPeripheral);
        w.set_circ(true);
        w.set_minc(true);
        w.set_psize(vals::Size::Bits32);
        w.set_msize(vals::Size::Bits32);
        w.set_en(true);
    });
    rcc::enable_and_reset::<TIM1>();
    // One each microsecond.
    pac::TIM1.arr().write(|w| w.set_arr(63));
    pac::TIM1.dier().write(|w| w.set_ude(true));
    pac::TIM1.cr1().write(|w| w.set_cen(true));
    ring
}

/// A package that is there at once.
struct Stored {
    file: &'static [u8],
    at: usize,
    /// This byte has another value.
    wrong: Option<usize>,
}

impl Stored {
    fn new(name: &str) -> Self {
        let file = made::FILES.iter().find(|(other, _)| *other == name).map_or(&[][..], |(_, file)| file);
        Self { file, at: 0, wrong: None }
    }
}

impl Source for Stored {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, Missed> {
        let count = into.len().min(self.file.len() - self.at);
        for (place, at) in into[..count].iter_mut().zip(self.at..) {
            *place = self.file[at] ^ u8::from(self.wrong == Some(at));
        }
        self.at += count;
        Ok(count)
    }
}

/// Where an app is opened, and what it has there.
struct Place<'p> {
    arena: &'p Arena,
    seat: &'p mut Seat,
    card: &'p dyn Card,
    screen: &'p Screen,
    window: &'p Window,
    /// What is in the file. Each time that it is saved it is in other blocks of the card, which has only a few.
    text: Option<&'static str>,
}

impl Place<'_> {
    async fn open(&mut self, name: &str, text: &'static str) -> talk::App<'_, Mute, Mute> {
        let Self { arena, seat, card, screen, window, text: is_there } = self;
        let mut room = [0; LONGEST_CARD];
        let checked = defmt::unwrap!(Checked::new(&mut Stored::new(name), &mut room).ok());
        let mut block = defmt::unwrap!(arena.block(checked.package().memory()));
        let base = block.start().addr().get() as u32;
        let allowed = checked.allow(checked.package().card.rights, None);
        let placed = defmt::unwrap!(load(&mut Stored::new(name), &allowed, block.bytes(), base).ok());
        // The trial is where it can go wrong, so it says why and does not go on.
        if *is_there != Some(text) {
            defmt::unwrap!(put(*card, text).await.ok());
            *is_there = Some(text);
        }
        let home = defmt::unwrap!(Home::new(*card, HOME, allowed.rights(), None));
        let cage = defmt::unwrap!(Cage::new(seat, block, &placed));
        Guest::new(cage, home, &errand::Worker, Mute, Mute, screen, window)
    }

    /// What happens to an app here and to the same one in a cage, and whether both show the same after each step.
    async fn compare<A: App>(
        &mut self,
        found: &mut Findings,
        what: &str,
        steps: usize,
        step: impl Fn(usize) -> Event<'static>,
    ) {
        let text = if A::ABOUT.id == QrCode::ABOUT.id { LINK } else { BOOK };
        let screen = self.screen;
        let mut guest = self.open(A::ABOUT.id, text).await;
        let (mut random, mut files, mut sound, mut device) = (Random::new(RANDOM), Memory { text }, Mute, Mute);
        let mut hardware = NoHardware;
        let mut now = u32::MAX - 3_000;
        let mut here = {
            let with = &mut with(now, &mut random, &mut files, &mut sound, &mut device, &mut hardware);
            let mut here = A::open(None, with);
            here.opened(None, with);
            here
        };
        let mut opened = talk::tell(&mut guest, Event::Open { file: None, random: RANDOM }, at(now), |_| ()).await;
        let mut same = 0;
        for number in 0..steps {
            same += u32::from(opened.is_ok() && looks_as(&here, screen) && is_as(&here, screen));
            now = now.wrapping_add(170);
            let event = step(number);
            let with = &mut with(now, &mut random, &mut files, &mut sound, &mut device, &mut hardware);
            match event {
                Event::Touch { touch, is_ok } => drop(here.touch(touch, is_ok, with)),
                Event::Wake => drop(here.wake(with)),
                Event::Answered(Answer::File(name)) => {
                    let mut file = Line::default();
                    let _ = file.write_str(name);
                    here.answered(Known::File(&file), with);
                }
                _ => {}
            }
            opened = talk::tell(&mut guest, event, at(now), |_| ()).await;
        }
        same += u32::from(opened.is_ok() && looks_as(&here, screen));
        found.check(what, same, steps as u32 + 1);
        keep(found, screen);
    }
}

/// The one file of whatever app is open.
async fn put(card: &dyn Card, text: &str) -> Result<(), Error> {
    const ALL: Folder = Folder::new("apps_data");
    const OWN: Folder = Folder::new("apps_data/trial");
    let mut files = CardFiles::new(card);
    for folder in [ALL, OWN] {
        match files.make_folder(folder.itself()).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    let mut saving = files.save(OWN.path(FILE)?).await?;
    saving.write(text.as_bytes()).await?;
    saving.finish().await
}

#[inline(never)]
fn refuse(arena: &Arena, found: &mut Findings) {
    let mut room = [0; LONGEST_CARD];
    let length = Stored::new("tetris").file.len();
    let before = Instant::now();
    let checked = Checked::new(&mut Stored::new("tetris"), &mut room);
    let took = before.elapsed().as_micros() as u32;
    found.is("a whole package is known to be whole, in 200 ms at most", took < 200_000);
    let Ok(checked) = checked else { return };
    let allowed = checked.allow(checked.package().card.rights, None);
    let mut block = defmt::unwrap!(arena.block(checked.package().memory()));
    let base = block.start().addr().get() as u32;
    let changed = &mut Stored { wrong: Some(length / 2), ..Stored::new("tetris") };
    let answer = load(changed, &allowed, block.bytes(), base);
    found.is("one that changed after the question", answer == Err(Refusal::Changed));
    let answer = load(&mut Stored::new("counter"), &allowed, block.bytes(), base);
    found.is("another one than the person allowed", answer == Err(Refusal::NotAllowed));
}

/// What a picture says besides, of how the next one comes out of it, does not cross for a drawing.
fn looks_as(here: &impl App, screen: &Screen) -> bool {
    print_of_app(here) == print(screen)
}

fn is_as(here: &impl App, screen: &Screen) -> bool {
    (here.is_playing(), here.keeps_light()) == (screen.is_playing(), screen.keeps_light())
}

fn at(time: u32) -> Now {
    let (language, units, turn) = (Language::Portuguese, Units::Metric, Turn::Landscape);
    let (battery, naming) = (Battery::default(), Naming::default());
    Now { time, language, units, name: Name::new(NAME), turn, clock: CLOCK, battery, naming }
}

/// The same for the app that runs here.
fn with<'a>(
    now: u32,
    random: &'a mut Random,
    files: &'a mut Memory,
    sound: &'a mut Mute,
    device: &'a mut Mute,
    hardware: &'a mut NoHardware,
) -> With<'a> {
    let Now { language, units, turn, clock, battery, naming, .. } = at(now);
    With {
        now,
        language,
        units,
        name: NAME,
        turn,
        clock,
        battery,
        naming,
        random,
        files,
        sound,
        device,
        hardware,
        room: &mut [],
    }
}

/// A number for all dots of a picture. There is not enough of the stack for two pictures below everything else.
#[derive(PartialEq, Eq)]
struct Print(u64);

impl Print {
    fn of(frame: &Frame) -> Self {
        // As FNV-1a has it.
        let add = |sum: u64, byte: &u8| (sum ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        Self(frame.strips().flatten().fold(0xcbf2_9ce4_8422_2325, add))
    }
}

#[inline(never)]
fn print(screen: &Screen) -> Print {
    let mut frame = Frame::new();
    screen.show(&mut |view| draw(view, &mut frame));
    Print::of(&frame)
}

#[inline(never)]
fn print_of_app(app: &impl App) -> Print {
    let mut frame = Frame::new();
    app.show(Language::Portuguese, &mut |view| draw(view, &mut frame));
    Print::of(&frame)
}

#[inline(never)]
fn keep(found: &mut Findings, screen: &Screen) {
    let mut frame = Frame::new();
    screen.show(&mut |view| draw(view, &mut frame));
    found.keep(&frame);
}

fn draw(view: &View<'_>, frame: &mut Frame) {
    view.draw(&mut Canvas::new(frame, Turn::Landscape, Moment::default()));
}

/// The deeds of firmware/apps/examples/hostile.rs, and how each has to end. Those that need a whole card are in
/// mods_test.rs.
async fn attack(place: &mut Place<'_>, found: &mut Findings) {
    let Place { arena, screen, .. } = *place;
    const RAM: End = End::Broke(Fault::Memory(Some(0x2000_0000)));
    // Where that is depends on what the compiler makes of it.
    const FAILED: End = End::Failed(0);
    let deeds: [(&str, Option<End>); 18] = [
        ("/loop", Some(End::Hung)),
        ("/write outside", Some(RAM)),
        // Where that is depends on where the app is.
        ("/write its code", None),
        ("/read a register", Some(End::Broke(Fault::Memory(Some(0x4800_0010))))),
        ("/read the core", Some(End::Broke(Fault::Memory(Some(0xE000_E100))))),
        ("/jump out", Some(End::Broke(Fault::Code))),
        ("/jump to its data", Some(End::Broke(Fault::Code))),
        ("/bad length", Some(End::Nonsense)),
        ("/bad call", Some(End::Nonsense)),
        ("/bad stack", Some(End::Broke(Fault::Stack))),
        ("/fill the stack", None),
        ("/ask forever", Some(End::Hung)),
        ("/panic", Some(FAILED)),
        ("/panic in a save", Some(FAILED)),
        ("/panic later in a save", Some(FAILED)),
        // It goes on where it was, whatever is there by then, and says something that is no call.
        ("/frame under a list", Some(End::Nonsense)),
        ("/frame under what is read", Some(End::Nonsense)),
        ("/place under what is read", Some(End::Nonsense)),
    ];
    let all = arena.free();
    for (deed, wanted) in deeds {
        let asked = Cell::new(0);
        let mut guest = place.open("hostile", BOOK).await;
        let opened = talk::tell(&mut guest, Event::Open { file: Some(deed), random: 0 }, at(0), |_| ()).await;
        let before = print(screen);
        let start = Instant::now();
        let (end, ticks, is_shown) =
            beside(talk::tell(&mut guest, OK, at(20), |_| asked.set(1)), || print(screen) == before).await;
        let took = start.elapsed().as_millis() as u32;
        let is_right = match (end, wanted) {
            (Err(End::Broke(Fault::Memory(Some(_)) | Fault::Stack)), None) => true,
            (Err(End::Failed(at)), Some(FAILED)) => at != 0,
            (end, wanted) => end.err() == wanted,
        };
        found.is(deed, opened.is_ok() && is_right && asked.get() == 0);
        if end == Err(End::Hung) {
            // It gets two seconds, and everything else goes on for all of them.
            found.is("  others had their turn, and its screen was there", ticks >= took / 10 / 2 && is_shown);
            // What it waits for the card comes on top of its own time.
            let most = if deed == "/loop" { 2_600 } else { 10_000 };
            found.is("  it was stopped in time", took <= most);
        }
        // Nothing gets it to go on.
        let after = talk::tell(&mut guest, Event::Wake, at(40), |_| ()).await;
        let is_over = after == end;
        drop(guest);
        if !is_over || arena.free() != all {
            found.check("  it was over, and its memory is free", arena.free() as u32, all as u32 + 1);
        }
    }

    // One that wants its turn again at once, for ever, does not get it more often than the display has pictures.
    let mut guest = place.open("hostile", BOOK).await;
    let file = Some("/say forever");
    let opened = talk::tell(&mut guest, Event::Open { file, random: 0 }, at(1000), |_| ()).await;
    found.is("one that says it has more to do is asked 10 ms later", opened.is_ok() && screen.wakes() == Some(1010));
    drop(guest);

    // The person leaves in the middle, and another app comes at once.
    let mut guest = place.open("hostile", BOOK).await;
    let _ = talk::tell(&mut guest, Event::Open { file: Some("/loop"), random: 0 }, at(0), |_| ()).await;
    let left = select(talk::tell(&mut guest, OK, at(20), |_| ()), Timer::after_millis(30)).await;
    drop(guest);
    found.is("Back stops one in the middle", matches!(left, Either::Second(())) && arena.free() == all);
    let mut guest = place.open("hostile", BOOK).await;
    let opened = talk::tell(&mut guest, Event::Open { file: None, random: 0 }, at(0), |_| ()).await;
    let did = talk::tell(&mut guest, OK, at(20), |did| did == Did::Moved).await;
    found.is("the next one runs", opened.is_ok() && did == Ok(true));
    let left = talk::tell(&mut guest, Event::Back, at(40), |did| did == Did::Closed).await;
    found.is(
        "it closes by itself",
        left == Ok(true) && talk::tell(&mut guest, OK, at(60), |_| ()).await == Err(End::Stopped),
    );
}

/// The longest that a task which sleeps for 10 ms may wait for its turn beside a picture of an app, in milliseconds. The two
/// are among the hardest ones for what draws them, which was looked for among the texts that a message has room for.
const LONGEST_WAIT: u32 = 30;

async fn hold(place: &mut Place<'_>, found: &mut Findings) {
    let screen = place.screen;
    for (file, what) in [
        ("/long details", "ms that others wait for the longest details"),
        ("/long page", "ms that others wait for the longest page"),
    ] {
        let mut guest = place.open("hostile", BOOK).await;
        let mut is_right =
            talk::tell(&mut guest, Event::Open { file: Some(file), random: 0 }, at(0), |_| ()).await.is_ok();
        let longest = Cell::new(0);
        let others = async {
            loop {
                let before = Instant::now();
                Timer::after(Duration::from_millis(10)).await;
                longest.set(longest.get().max(before.elapsed().as_millis() as u32));
            }
        };
        let app = async {
            for (turn, now) in Turn::ALL.into_iter().cycle().zip(1..=6) {
                let mut frame = Frame::new();
                is_right &= screen.show(&mut |view| view.draw(&mut Canvas::new(&mut frame, turn, Moment::default())));
                is_right &= screen.wakes() == Some(now * 10);
                Timer::after_millis(10).await;
                is_right &= talk::tell(&mut guest, Event::Wake, at(now * 10), |_| ()).await.is_ok();
            }
        };
        let _ = select(app, others).await;
        found.is(file, is_right);
        found.check(what, longest.get().max(LONGEST_WAIT), LONGEST_WAIT);
    }
}

const OK: Event<'static> = Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true };

/// Does something each 10 ms until the work is done. It says how often that was, and whether it always held.
async fn beside<T>(work: impl Future<Output = T>, holds: impl Fn() -> bool) -> (T, u32, bool) {
    let (mut ticks, mut held) = (0, true);
    let others = async {
        loop {
            Timer::after(Duration::from_millis(10)).await;
            held &= holds();
            ticks += 1;
        }
    };
    match select(work, others).await {
        Either::First(done) => (done, ticks, held),
        Either::Second(never) => never,
    }
}

/// None of the apps here plays anything, or does more with the device.
struct Mute;

impl Sound for Mute {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }

    fn add(&mut self, _: &[Note]) -> usize {
        0
    }

    fn stream(&mut self, _: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}

impl kit::Device for Mute {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _: LogLevel, _: &str) {}

    fn micros(&mut self) -> u32 {
        Instant::now().as_micros() as u32
    }
}

impl Slots for Mute {
    async fn work(&mut self, _: u8, _: Crypt, _: &Block, _: &mut [Block]) -> Result<(), NoKey> {
        Err(NoKey::Empty)
    }
}

/// A folder with one file, that takes whatever is saved and keeps none of it.
struct Memory {
    text: &'static str,
}

impl Memory {
    fn text(&self, name: &str) -> Result<&[u8], Trouble> {
        if name == FILE { Ok(self.text.as_bytes()) } else { Err(Trouble::Gone) }
    }
}

/// For the app that runs here.
impl Files for Memory {
    fn list(&mut self, _: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        each(Entry { name: FILE, is_folder: false, size: self.text.len() as u32, changed: None, place: 0 });
        Ok(())
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let left = self.text(name)?.get(from as usize..).unwrap_or_default();
        let count = left.len().min(into.len());
        into[..count].copy_from_slice(&left[..count]);
        Ok(count)
    }

    fn save(&mut self, _: &str, _: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        while fill(&mut [0; 64]) > 0 {}
        Ok(())
    }

    fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        self.text(name).map(|text| text.len() as u32)
    }

    fn write(&mut self, _: &str, _: u32, _: &[u8]) -> Result<usize, Trouble> {
        Err(Trouble::Protected)
    }

    fn add(&mut self, _: &str, _: &[u8]) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn lengthen(&mut self, _: &str, _: u32) -> Result<u32, Trouble> {
        Err(Trouble::Protected)
    }

    fn replace(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn rename(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.text(name).map(drop)
    }

    fn shorten(&mut self, _: &str, _: u32) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn make_folder(&mut self, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn space(&mut self) -> Result<Space, Trouble> {
        Err(Trouble::NoCard)
    }
}
