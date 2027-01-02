// SPDX-License-Identifier: GPL-3.0-only

//! Puts the store on trial: it says what it finds there when it starts, and then changes one value after the other for as
//! long as it runs. scripts/store-test/run.py runs it in the emulator, takes its power away, and says if it held.

#![no_std]
#![no_main]

use core::{
    array,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{
    Peri, interrupt,
    interrupt::{InterruptExt, Priority},
    peripherals::FLASH,
};
use embassy_time::{Duration, Instant, TICK_HZ, Timer};
use oxiflipper_kept::{self as kept, Pages, Piece};
use oxiflipper_ports::Store as _;
use oxiflipper_ui::LockRecord;
use panic_probe as _;

#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/errand.rs"]
#[expect(dead_code, reason = "nothing here asks what is left of it")]
mod errand;
#[path = "../src/flash.rs"]
#[expect(dead_code, reason = "only the pages of the store are on trial")]
mod flash;
#[path = "../src/log.rs"]
#[expect(dead_code, reason = "nobody reads the log here")]
mod log;
#[path = "../src/ports"]
mod ports {
    #[expect(
        dead_code,
        reason = "nothing here waits for a quiet moment without having something to write, or asks for what was lost"
    )]
    pub mod store;
}
#[path = "../src/second_core.rs"]
#[expect(dead_code, reason = "it is off here")]
mod second_core;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/stand.rs"]
#[expect(dead_code, reason = "only the one stack is used here")]
mod stand;
#[path = "../src/time.rs"]
mod time;

use flash::{Flash, KeptPages};
use ports::store::{
    self, Found, Store, Unusable,
    table::{ALL, HELD, LOCK, SETTINGS},
};
use second_core::SecondCore;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Of each value, the number of the change that it is from. 0 is for none, and [`BROKEN`] for one that is not whole.
    found: [AtomicU32; ALL.len()],
    /// How many pieces of the store cannot be read, and how long it took to read all values, in microseconds.
    torn: AtomicU32,
    reading: AtomicU32,
    /// The line of the first thing that is not as it should be.
    wrong: AtomicU32,
    is_ready: AtomicU32,
    /// The last change that was begun, and the last one that is said to be in the flash.
    begun: AtomicU32,
    written: AtomicU32,
}

const BROKEN: u32 = u32::MAX;

static REPORT: Report = Report {
    mark: *b"oxi store test 1",
    found: [const { AtomicU32::new(0) }; ALL.len()],
    torn: AtomicU32::new(0),
    reading: AtomicU32::new(0),
    wrong: AtomicU32::new(0),
    is_ready: AtomicU32::new(0),
    begun: AtomicU32::new(0),
    written: AtomicU32::new(0),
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
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(p.FLASH)));
    loop {
        asm::wfi();
    }
}

/// What tasks share here does not have to be `Sync`, because they all run on one executor. So one of them makes it.
#[embassy_executor::task]
async fn begin(part: Peri<'static, FLASH>) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let flash: &Flash = defmt::unwrap!(cortex_m::singleton!(: Flash = Flash::new(part)));
    let core: &SecondCore = defmt::unwrap!(cortex_m::singleton!(: SecondCore = SecondCore::new()));
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(flash, core)));
    // Before anything runs that could write, as the firmware reads it before its first screen.
    let last = look(store);
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(change(store, last)));
}

/// The value at this place of the table after this change. Each has another length, from almost nothing to all that it can
/// be.
fn value(at: usize, change: u32, room: &mut [u8; HELD]) -> &[u8] {
    let limit = usize::from(ALL[at].key.limit);
    let length = 4 + change as usize * 397 % (limit - 3);
    let value = &mut room[..length];
    value.iter_mut().enumerate().for_each(|(place, byte)| *byte = (place as u32 * 7 + change * 13) as u8);
    value[..4].copy_from_slice(&change.to_le_bytes());
    value
}

/// Says what is there, and which change was the last one.
#[inline(never)]
fn look(store: &Store) -> u32 {
    let torn = (0..KeptPages::COUNT * flash::PAGE as usize).step_by(size_of::<Piece>());
    let torn = torn.filter(|from| KeptPages.read(*from, &mut [0; size_of::<Piece>()]).is_err()).count();
    REPORT.torn.store(torn as u32, Relaxed);

    let (mut there, mut wanted) = ([0; HELD], [0; HELD]);
    let start = Instant::now();
    for item in &ALL {
        store.read(item, &mut there);
    }
    REPORT.reading.store((start.elapsed().as_ticks() * 1_000_000 / TICK_HZ) as u32, Relaxed);
    let changes: [u32; ALL.len()] = array::from_fn(|at| {
        let Some(length) = store.read(&ALL[at], &mut there) else { return 0 };
        let Some((change, _)) = there[..length].split_first_chunk() else { return BROKEN };
        let change = u32::from_le_bytes(*change);
        if there[..length] == *value(at, change, &mut wanted) { change } else { BROKEN }
    });
    REPORT.found.iter().zip(changes).for_each(|(place, change)| place.store(change, Relaxed));
    changes.into_iter().filter(|change| *change != BROKEN).max().unwrap_or(0)
}

#[embassy_executor::task]
async fn change(store: &'static Store, last: u32) {
    const LONG: Duration = Duration::from_secs(30);
    if last == 0 {
        try_the_port(store).await;
    }
    REPORT.is_ready.store(1, Relaxed);
    let mut room = [0; HELD];
    let mut change = last;
    loop {
        change += 1;
        let at = change as usize % ALL.len();
        REPORT.begun.store(change, Relaxed);
        check!(store.keep(&ALL[at], value(at, change, &mut room)).is_ok());
        check!(store.all_written(LONG).await);
        REPORT.written.store(change, Relaxed);
    }
}

/// What a caller of the port relies on. It leaves nothing there.
async fn try_the_port(store: &Store) {
    const SHORT: Duration = Duration::from_millis(200);
    const LONG: Duration = Duration::from_secs(30);
    let mut room = [0; 40];
    let is_there = |text: &'static [u8]| {
        let mut left = text;
        store.show("settings", &mut |part| left = left.strip_prefix(part).unwrap_or(b"something else"));
        left.is_empty()
    };

    // It counts at once, and nothing is erased while a person is at the keys. The store is empty, so it needs an erase.
    check!(store.find_lock(&mut room) == Ok(None));
    store.key_pressed();
    check!(give(store, b"dark: true\n") && is_there(b"dark: true\n"));
    Timer::after(SHORT).await;
    check!(is_blank());
    Timer::after_secs(3).await;
    check!(!is_blank() && is_there(b"dark: true\n"));

    // Nothing is written while something is timed, also when somebody waits for it. Every store begins with a lock.
    let timed = store.hold_still();
    check!(matches!(store.look_for(&LOCK), Found::Written));
    check!(store.keep(&LOCK, b"up up down").is_ok());
    check!(!store.all_written(SHORT).await && matches!(store.look_for(&LOCK), Found::Waits));
    check!(!store.is_written(&LOCK, SHORT).await);
    drop(timed);
    // The settings came first, and the store has a lock all the same.
    let first = kept::Store::open(&KeptPages);
    let first = first.as_ref().and_then(|store| store.find(&KeptPages, LOCK.key.number));
    check!(first.is_some_and(|value| value.length() == LockRecord::SIZE));
    check!(store.is_written(&LOCK, LONG).await && matches!(store.look_for(&LOCK), Found::Written));
    check!(store.find_lock(&mut room) == Ok(Some(10)));
    check!(store.find_lock(&mut room[..9]) == Err(Unusable::Foreign));
    check!(store.read(&LOCK, &mut room) == Some(10) && room.starts_with(b"up up down"));

    check!(store.forget(&LOCK).is_ok() && store.read(&LOCK, &mut room).is_none());
    check!(store.all_written(LONG).await && store.find_lock(&mut room) == Err(Unusable::Lost));
    check!(!give(store, &[b'#'; SETTINGS.key.limit as usize + 1]) && is_there(b"dark: true\n"));
    check!(store.forget(&SETTINGS).is_ok() && store.all_written(LONG).await);
    check!(store.read(&SETTINGS, &mut room).is_none());
}

fn is_blank() -> bool {
    let mut piece = [0; size_of::<Piece>()];
    let mut pieces = (0..KeptPages::COUNT * flash::PAGE as usize).step_by(size_of::<Piece>());
    pieces.all(|from| KeptPages.read(from, &mut piece).is_ok() && piece == [0xff; _])
}

/// As an area gives its settings, in parts.
fn give(store: &dyn oxiflipper_ports::Store, text: &[u8]) -> bool {
    let mut left = text;
    let fill = &mut |room: &mut [u8]| {
        let (now, later) = left.split_at(room.len().min(left.len()).min(5));
        room[..now.len()].copy_from_slice(now);
        left = later;
        now.len()
    };
    store.keep("settings", fill).is_ok()
}
