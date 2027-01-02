// SPDX-License-Identifier: GPL-3.0-only

//! The card, the store and the owner of the theme, as the firmware has them, and a person who chooses one theme after the
//! other. What they chose is in the store, so the next start knows it. scripts/theme-test/run.py runs it in the emulator,
//! with a card and without one, takes its power away, and says if it held.
//!
//! It writes the pages of the theme and of the settings, so it must not run on a device that somebody uses.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::{Duration, Instant, TICK_HZ, Timer, with_timeout};
use oxiflipper_design::{Align, Canvas, Frame, Icon, Moment, Text, Turn, Weight, theme::Theme};
use oxiflipper_rescue::Crc;
use panic_probe as _;

#[path = "../src/arena.rs"]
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
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod kept;
#[path = "../src/keys.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod keys;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "only run.py reads the log")]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod theme;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    #[expect(dead_code, reason = "the others have no work here")]
    pub mod files;
    #[allow(dead_code, reason = "this needs only some of it")]
    pub mod store;
}
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "it is off here")]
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
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::{Arena, code_with};
use board::Board;
use platform::theme::{self, Tools, Wardrobe};
use ports::{
    files::Desks,
    store::{self, Store, table::SETTINGS},
};
use shared::Shared;

/// The large one takes nearly all of the pages, and the small one is what most of them have.
const NAMES: [&str; 2] = ["Small", "Large"];

/// Something else that is open. It is smaller than the code.
const OTHER: Layout = Layout::new::<[u64; 1_500]>();
/// With this much taken, the code has its memory. Who reads it takes little beside the other one.
const CODE: usize = 16_000;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How often it was chosen, by the store. The last bit says which one that is.
    choice: AtomicU32,
    /// The same, as the store had it at the start.
    kept: AtomicU32,
    /// The picture at the start, before any card is read, and how long it took to look through the flash for it, in
    /// microseconds.
    first: AtomicU32,
    looking: AtomicU32,
    /// The picture now, and what it would be without a theme.
    now: AtomicU32,
    ours: AtomicU32,
    /// Themes that came to the screens since the start, and how long that took at least and at most, in milliseconds.
    taken: AtomicU32,
    quickest: AtomicU32,
    slowest: AtomicU32,
    /// How long everything else had to wait at most, in milliseconds.
    stood_still: AtomicU32,
    /// How often the code for it had memory since the start, how often it ran, and where it was last.
    loads: AtomicU32,
    runs: AtomicU32,
    code_at: AtomicU32,
    /// Both as they were at the last choice.
    loads_then: AtomicU32,
    runs_then: AtomicU32,
    /// What is taken of the arena, and the most that was, in bytes.
    taken_room: AtomicU32,
    most_room: AtomicU32,
    /// The line of the first thing that is not as it should be.
    wrong: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi theme test1\0",
    choice: AtomicU32::new(0),
    kept: AtomicU32::new(0),
    first: AtomicU32::new(0),
    looking: AtomicU32::new(0),
    now: AtomicU32::new(0),
    ours: AtomicU32::new(0),
    taken: AtomicU32::new(0),
    quickest: AtomicU32::new(u32::MAX),
    slowest: AtomicU32::new(0),
    stood_still: AtomicU32::new(0),
    loads: AtomicU32::new(0),
    runs: AtomicU32::new(0),
    code_at: AtomicU32::new(0),
    loads_then: AtomicU32::new(0),
    runs_then: AtomicU32::new(0),
    taken_room: AtomicU32::new(0),
    most_room: AtomicU32::new(0),
    wrong: AtomicU32::new(0),
};

macro_rules! check {
    ($holds:expr) => {
        if !$holds {
            _ = REPORT.wrong.compare_exchange(0, line!(), Relaxed, Relaxed);
        }
    };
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

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(board.card, shared)));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(card: board::Card, shared: &'static Shared) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let keeper = card_keeper(card, shared);
    let Shared { flash, second_core: core, .. } = shared;
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(flash, core)));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));

    let mut choice = [0; 4];
    store.read(&SETTINGS, &mut choice);
    let choice = u32::from_le_bytes(choice);
    let before = Instant::now();
    // As a new device, it has the original until they choose.
    let chosen = if choice == 0 { Text::default() } else { name(choice) };
    let wardrobe: &Wardrobe = defmt::unwrap!(cortex_m::singleton!(: Wardrobe = theme::wardrobe(chosen)));
    REPORT.looking.store((before.elapsed().as_ticks() * 1_000_000 / TICK_HZ) as u32, Relaxed);
    REPORT.kept.store(choice, Relaxed);
    REPORT.choice.store(choice, Relaxed);
    REPORT.ours.store(picture(None), Relaxed);
    let mut worn = None;
    wardrobe.dress(|theme| worn = theme);
    REPORT.now.store(picture(worn), Relaxed);
    REPORT.first.store(picture(worn), Relaxed);

    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let Desks { device, .. } = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    let desk = defmt::unwrap!(cortex_m::singleton!(: Mutex<NoopRawMutex, ports::files::OwnDesk> = Mutex::new(device)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(theme::run(wardrobe, Tools { flash, core, store, desk, arena, keeper })));
    tasks.spawn(defmt::unwrap!(tick(arena)));
    tasks.spawn(defmt::unwrap!(person(wardrobe, store, arena, choice, worn.is_some())));
}

fn name(choice: u32) -> Text<64> {
    Text::of(NAMES[choice as usize % NAMES.len()])
}

/// A sum of what a screen shows with it: letters of three kinds, and two icons.
fn picture(theme: Option<Theme<'static>>) -> u32 {
    let mut frame = Frame::new();
    let canvas = &mut Canvas::new(&mut frame, Turn::Landscape, Moment::default()).in_theme(theme.as_ref());
    canvas.write("HOME MADE", 2, 2, Align::Left, Weight::Regular);
    canvas.write("HOME MADE", 2, 14, Align::Left, Weight::Bold);
    canvas.draw(&canvas.icon(Icon::Folder), 2, 30);
    canvas.draw(&canvas.icon(Icon::Star), 20, 30);
    let mut sum = Crc::new();
    frame.strips().for_each(|strip| sum.add(strip));
    sum.sum()
}

/// Whoever draws. They choose the other theme as soon as they see the one that they chose.
#[embassy_executor::task]
async fn person(wardrobe: &'static Wardrobe, store: &'static Store, arena: &'static Arena, last: u32, is_worn: bool) {
    const LONG: Duration = Duration::from_secs(60);
    let mut choice = last;
    if last > 0 && !is_worn {
        // The power went in the middle of it. It comes from the card again, and nobody has to choose.
        see(wardrobe).await;
    }
    loop {
        choice += 1;
        check!(store.keep(&SETTINGS, &choice.to_le_bytes()).is_ok());
        check!(store.all_written(LONG).await);
        // The key that they chose with. Nothing is erased for two seconds after it.
        store.key_pressed();
        let before = Instant::now();
        // Something else can be open, and then the code goes to another place.
        let _other = (choice % 4 < 2).then(|| defmt::unwrap!(arena.block_beside(OTHER)));
        REPORT.loads_then.store(REPORT.loads.load(Relaxed), Relaxed);
        REPORT.runs_then.store(REPORT.runs.load(Relaxed), Relaxed);
        wardrobe.choose(&name(choice));
        REPORT.choice.store(choice, Relaxed);
        see(wardrobe).await;
        let took = before.elapsed().as_millis() as u32;
        check!(took >= 2000);
        REPORT.quickest.fetch_min(took, Relaxed);
        REPORT.slowest.fetch_max(took, Relaxed);
        REPORT.taken.fetch_add(1, Relaxed);
        // They look at it, and so does run.py.
        Timer::after(Duration::from_secs(10)).await;
    }
}

/// Draws all that comes, until it is a theme.
async fn see(wardrobe: &Wardrobe) {
    loop {
        let mut worn = None;
        wardrobe.dress(|theme| worn = theme);
        REPORT.now.store(picture(worn), Relaxed);
        if worn.is_some() {
            return;
        }
        check!(with_timeout(Duration::from_secs(120), wardrobe.news()).await.is_ok());
    }
}

#[embassy_executor::task]
async fn tick(arena: &'static Arena) {
    const EVERY: Duration = Duration::from_millis(5);
    let (mut last, mut before, mut was_there) = (Instant::now(), None, false);
    loop {
        Timer::after(EVERY).await;
        // It is right behind what is free.
        let at = arena.gap(0).map_or(0, |gap| gap.end as u32);
        let now = code_with(at).map(|code| code.start);
        if let (None, Some(start)) = (before, now) {
            REPORT.runs.fetch_add(1, Relaxed);
            REPORT.code_at.store(start, Relaxed);
        }
        before = now;
        let is_there = arena.size() - arena.free() > CODE;
        REPORT.loads.fetch_add((is_there && !was_there).into(), Relaxed);
        was_there = is_there;
        REPORT.taken_room.store((arena.size() - arena.free()) as u32, Relaxed);
        REPORT.most_room.store((arena.size() - arena.least_free()) as u32, Relaxed);
        let late = last.elapsed().as_millis().saturating_sub(EVERY.as_millis());
        REPORT.stood_still.fetch_max(late as u32, Relaxed);
        last = Instant::now();
    }
}
