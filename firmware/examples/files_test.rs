// SPDX-License-Identifier: GPL-3.0-only

//! The firmware without Bluetooth and modules, and with it jobs that ask for files at their desks, as an area does, and
//! two who listen to how the card is. One of the jobs saves so slowly that the others hear that the card is in use, and
//! one has its files in a disk image.
//! scripts/files-test/run.py runs it in the emulator, takes the card out meanwhile, and says if everything held.
//!
//! It writes only in its own folder, `oxi`, but it must not run on a device whose card somebody needs.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    ops::ControlFlow,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, SendSpawner, Spawner};
use embassy_futures::select::select;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Instant, Timer};
use oxiflipper_card::Seen;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Card, Files, Folder, ImageSlot, Path, Sheet, close_image, open_image, serve_image};
use oxiflipper_storage::{Error, Place, sd};

#[path = "../src/areas.rs"]
mod areas;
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
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/curve/mod.rs"]
mod curve;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "trial/first.rs"]
mod first;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interface.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod interface;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/ports/mod.rs"]
mod ports;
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
#[path = "../src/tasks.rs"]
mod tasks;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/trial.rs"]
mod trial;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
mod watch;

mod made {
    #![allow(dead_code, reason = "nothing here opens a part")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use board::Board;
use first::First;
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
    /// Files of the image that were saved and right.
    in_image: AtomicU32,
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
    in_image: AtomicU32::new(0),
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
    let (tasks, parts) = start();
    tasks.spawn(defmt::unwrap!(begin(parts)));
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    first: First,
    display: display::Wires,
    identity: Identity,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() -> (SendSpawner, Parts) {
    let mut board = Board::take();
    crash::protect(&mut board.memory_protection);
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let (card, display, keys) = (board.card, board.display, board.keys);
    let first = first::make(card, shared);
    let parts = Parts { shared, first, display, identity: board.identity, keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    (EXECUTOR.start(interrupt::LCD), parts)
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, first, display, identity, keys } = parts;
    let (keeper, arena) = (first.keeper, first.arena);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { front, listening, asked, beacon, settings, guest, device, .. } =
        platform::card::start(tasks, keeper, &ports::clock::Ticking);
    let around = first::around(first, shared, &identity);
    tasks.spawn(defmt::unwrap!(platform::rooms::run(around.shelves, keeper)));
    let wires = interface::Wires { display, panel: identity.panel, bus: &shared.display_and_card, keys };
    tasks.spawn(defmt::unwrap!(interface::run(wires, around)));

    for heard in &REPORT.heard {
        tasks.spawn(defmt::unwrap!(listen(keeper, heard)));
    }
    for (number, desk) in [front, listening, asked].into_iter().enumerate() {
        tasks.spawn(defmt::unwrap!(work(number as u32, desk)));
    }
    tasks.spawn(defmt::unwrap!(change_the_mind(beacon)));
    tasks.spawn(defmt::unwrap!(change_the_mind(settings)));
    tasks.spawn(defmt::unwrap!(save_slowly(guest, device)));
    tasks.spawn(defmt::unwrap!(use_image(keeper, arena)));
}

#[embassy_executor::task(pool_size = 2)]
async fn listen(keeper: &'static card::Keeper, heard: &'static Heard) {
    let mut listener = defmt::unwrap!(keeper.listen());
    loop {
        let seen = match listener.next().await {
            Seen::Missing => 1,
            Seen::Reading => 2,
            Seen::Ready { serial } => {
                platform::trash::tell(serial, false);
                3
            }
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

/// The same with files of a disk image that run.py put on the card. Who answers for it is in the arena, as in a job.
#[embassy_executor::task]
async fn use_image(keeper: &'static card::Keeper, arena: &'static arena::Arena) {
    let (sheet, slot) = (Sheet::new(), ImageSlot::new());
    let disk = defmt::unwrap!(placed::Placed::new(arena, || open(&slot, &sheet, keeper)));
    let uses = async {
        let image = defmt::unwrap!(FOLDER.path("disk.img").ok());
        let mut version = 0;
        loop {
            version += 1;
            let result = async {
                open_image(&slot, image).await?;
                save_and_read(0, version, &slot).await?;
                close_image(&slot).await
            };
            match result.await {
                Ok(()) => add(&REPORT.in_image),
                Err(error) => note(error),
            }
            Timer::after_millis(50).await;
        }
    };
    select(uses, disk).await;
}

async fn open<'s>(slot: &ImageSlot<'s>, sheet: &'s Sheet, keeper: &'static card::Keeper) {
    let lend = async || ports::files::turn(keeper).await;
    serve_image::<sd::Card<card::Socket>, _, _>(slot, lend, sheet, &ports::clock::Ticking).await
}

/// Asks what is in the folder, and goes away before the answer.
#[embassy_executor::task(pool_size = 2)]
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
