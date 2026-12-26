// SPDX-License-Identifier: GPL-3.0-only

//! The firmware without Bluetooth and modules, and with it jobs that ask for files at their desks, as an area does, and
//! two who listen to how the card is. One of the jobs saves so slowly that the others hear that the card is in use.
//! scripts/files-test/run.py runs it in the emulator, takes the card out meanwhile, and says if everything held.
//!
//! It writes only in its own folder, `oxi`, but it must not run on a device whose card somebody needs.

#![no_std]
#![no_main]

use core::{
    ops::ControlFlow,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::select;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_card::{Outside, Seen};
use oxiflipper_ports::{Card, Clock, Files, Folder, Path};
use oxiflipper_storage::{Error, Place, Stamp};
use panic_probe as _;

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
#[path = "../src/cage.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod cage;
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
#[allow(dead_code, reason = "this needs only some of it")]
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
#[path = "../src/interface.rs"]
mod interface;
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
#[path = "../src/platform/mod.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod platform;
#[path = "../src/ports/mod.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod ports;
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
#[allow(dead_code, reason = "it has no job here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/trial.rs"]
mod trial;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use board::Board;
use shared::Shared;

const HEARD: usize = 128;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Since the start, by the clock of the firmware.
    millis: AtomicU32,
    /// Files that were saved, and files that were read and right.
    saved: AtomicU32,
    right: AtomicU32,
    /// Files that are not what was saved last.
    wrong: AtomicU32,
    /// The saves that take longer than anybody waits, and how often one of the others was told so.
    slow: AtomicU32,
    in_use: AtomicU32,
    /// Questions that nobody waited for in the end.
    dropped: AtomicU32,
    /// Answers that there is no card.
    gone: AtomicU32,
    /// Any other answer than those, and the last of them.
    others: AtomicU32,
    last: AtomicU32,
    /// How long somebody waited for an answer at most, in milliseconds.
    longest: AtomicU32,
    heard: [Heard; 2],
}

/// How the card was, one after the other.
#[repr(C)]
struct Heard {
    count: AtomicU32,
    seen: [AtomicU32; HEARD],
}

static REPORT: Report = Report {
    mark: *b"oxi files test1\0",
    millis: AtomicU32::new(0),
    saved: AtomicU32::new(0),
    right: AtomicU32::new(0),
    wrong: AtomicU32::new(0),
    slow: AtomicU32::new(0),
    in_use: AtomicU32::new(0),
    dropped: AtomicU32::new(0),
    gone: AtomicU32::new(0),
    others: AtomicU32::new(0),
    last: AtomicU32::new(0),
    longest: AtomicU32::new(0),
    heard: [const { Heard { count: AtomicU32::new(0), seen: [const { AtomicU32::new(0) }; HEARD] } }; 2],
};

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
    keeper: &'static card::Keeper,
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
    let keeper: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    let parts = Parts { shared, keeper, display: board.display, panel: board.identity.panel, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, keeper, display, panel, keys } = parts;
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, listening, asked, beacon, guest, device } =
        platform::card::start(tasks, keeper, &Ticks);
    tasks.spawn(defmt::unwrap!(interface::run(display, panel, &shared.display_and_card, keys)));

    for heard in &REPORT.heard {
        tasks.spawn(defmt::unwrap!(listen(keeper, heard)));
    }
    for (number, desk) in [front, listening, asked].into_iter().enumerate() {
        tasks.spawn(defmt::unwrap!(work(number as u32, desk)));
    }
    tasks.spawn(defmt::unwrap!(change_the_mind(beacon)));
    tasks.spawn(defmt::unwrap!(save_slowly(guest, device)));
}

struct Ticks;

impl Clock for Ticks {
    fn now(&self) -> u64 {
        Instant::now().as_millis()
    }

    fn date(&self) -> Stamp {
        card::Device.date()
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        if self.now() >= moment {
            return Poll::Ready(());
        }
        // A tick is no whole part of a millisecond, and the one that is right before it still says the one before.
        let moment = Instant::from_millis(moment) + Duration::from_ticks(1);
        embassy_time_driver::schedule_wake(moment.as_ticks(), cx.waker());
        Poll::Pending
    }
}

#[embassy_executor::task(pool_size = 2)]
async fn listen(keeper: &'static card::Keeper, heard: &'static Heard) {
    let mut listener = defmt::unwrap!(keeper.listen());
    loop {
        let seen = match listener.next().await {
            Seen::Missing => 1,
            Seen::Reading => 2,
            Seen::Ready { .. } => 3,
            Seen::Bad(_) => 4,
        };
        if let Some(place) = heard.seen.get(heard.count.load(Relaxed) as usize) {
            place.store(seen, Relaxed);
            add(&heard.count);
        }
    }
}

fn add(count: &AtomicU32) {
    count.fetch_add(1, Relaxed);
}

fn note(error: Error) {
    match error {
        // An open file knows that the card was away.
        Error::Gone | Error::Changed => add(&REPORT.gone),
        Error::InUse => add(&REPORT.in_use),
        _ => {
            add(&REPORT.others);
            REPORT.last.store(error as u32 + 1, Relaxed);
        }
    }
}

const FOLDER: Folder = Folder::new("oxi");
const NAMES: [&str; 4] = ["one.txt", "two.txt", "three.txt", "slow.txt"];

fn path(number: u32) -> Path<'static> {
    defmt::unwrap!(FOLDER.path(NAMES[number as usize]).ok())
}

/// What a file has at each place.
fn byte(number: u32, version: u32, at: usize) -> u8 {
    (version.wrapping_mul(31).wrapping_add(number * 7) as usize).wrapping_add(at ^ (at >> 8)) as u8
}

/// Saves its file, reads it again, and always knows what has to be in it.
#[embassy_executor::task(pool_size = 3)]
async fn work(number: u32, desk: ports::files::OwnDesk) {
    let mut desk = desk;
    let mut version = 0;
    loop {
        version += 1;
        let asked = Instant::now();
        let result = save_and_read(number, version, desk.card()).await;
        REPORT.millis.store(Instant::now().as_millis() as u32, Relaxed);
        if let Err(error) = result {
            if error == Error::InUse {
                REPORT.longest.fetch_max(asked.elapsed().as_millis() as u32, Relaxed);
            }
            note(error);
            Timer::after_millis(100).await;
        }
        Timer::after_millis(50).await;
    }
}

async fn save_and_read(number: u32, version: u32, card: &dyn Card) -> Result<(), Error> {
    const LENGTH: usize = 3000;
    let mut files = Files::new(card);
    let mut bytes = [0; 300];
    let mut saving = files.save(path(number)).await?;
    for start in (0..LENGTH).step_by(bytes.len()) {
        bytes.iter_mut().enumerate().for_each(|(at, into)| *into = byte(number, version, start + at));
        saving.write(&bytes).await?;
    }
    saving.finish().await?;
    add(&REPORT.saved);

    let mut file = files.open(path(number)).await?;
    let mut is_right = file.size() == LENGTH as u64;
    for start in (0..LENGTH).step_by(bytes.len()) {
        let count = files.read(&mut file, start as u64, &mut bytes).await?;
        is_right &= count == bytes.len();
        is_right &= bytes.iter().enumerate().all(|(at, found)| *found == byte(number, version, start + at));
    }
    add(if is_right { &REPORT.right } else { &REPORT.wrong });
    Ok(())
}

/// Asks what is in the folder, and goes away before the answer.
#[embassy_executor::task]
async fn change_the_mind(desk: ports::files::OwnDesk) {
    let mut desk = desk;
    let mut wait = 1;
    loop {
        let mut files = Files::new(desk.card());
        let list = files.list(FOLDER.itself(), Place::START, |_| ControlFlow::Continue(()));
        select(list, Timer::after_millis(wait)).await;
        add(&REPORT.dropped);
        wait = wait % 13 + 1;
        Timer::after_millis(40).await;
    }
}

/// Has the card for longer than anybody waits, and looks after that whether the file is whole.
#[embassy_executor::task]
async fn save_slowly(desk: ports::files::OwnDesk, other: ports::files::OwnDesk) {
    let (mut desk, mut other) = (desk, other);
    loop {
        Timer::after_secs(1).await;
        let result = async {
            let mut files = Files::new(desk.card());
            let mut saving = files.save(path(3)).await?;
            for _ in 0..5 {
                saving.write(&[b'a'; 100]).await?;
                Timer::after_secs(1).await;
            }
            saving.finish().await?;
            Files::new(other.card()).stat(path(3)).await
        }
        .await;
        match result {
            Ok(info) => add(if info.size == 500 { &REPORT.slow } else { &REPORT.wrong }),
            Err(error) => note(error),
        }
    }
}
