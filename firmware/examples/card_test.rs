// SPDX-License-Identifier: GPL-3.0-only

//! The firmware without Bluetooth and modules, and with it three jobs that never leave the SD card alone. scripts/card-test/run.py runs it in the
//! emulator, pulls the card out, cuts the power, walks through the menu, and says if everything held.
//!
//! It writes only in its own folders, `oxi` and `copied`, but it must not run on a device whose card somebody needs.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    ops::ControlFlow,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{interrupt, interrupt::InterruptExt, peripherals::PC10};
use embassy_time::{Instant, Timer};
use oxiflipper_card::Seen;
use oxiflipper_choices::Choices;
use oxiflipper_parts::identity::Identity;
use oxiflipper_storage::{Error, Place, sd::Slot};
use oxiflipper_ui::Shell;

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
#[path = "../src/feedback.rs"]
mod feedback;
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

use areas::App;
use arena::Arena;
use beside::beside;
use board::Board;
use interface::Around;
use platform::{chosen::Keepers, jobs::Foreman, presence, region::Country};
use ports::store::Store;
use rooms::{Rooms, Shelves};
use shared::Shared;

/// Each job has so many files of its own.
const FILES: usize = 6;
const JOBS: usize = 2;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Since the start, by the clock of the firmware.
    millis: AtomicU32,
    /// How often a card became ready, and how often one could not be used.
    ready: AtomicU32,
    unread: AtomicU32,
    /// Files that were saved, and files that were read and right.
    saved: AtomicU32,
    right: AtomicU32,
    /// Files with bytes that nobody wrote there, and ones that are older than what was finished.
    wrong: AtomicU32,
    /// Answers that there is no card, and that it is full.
    gone: AtomicU32,
    full: AtomicU32,
    /// Any other answer than those, and the last of them.
    others: AtomicU32,
    last: AtomicU32,
    /// The files of `given` were all copied, so many of them.
    copied: AtomicU32,
    is_copied: AtomicU32,
    /// The card has no power at this moment, and how often that was.
    is_cut: AtomicU32,
    cuts: AtomicU32,
    /// In bytes for each second: for each size a write and a read.
    speeds: [AtomicU32; 12],
    /// The last version of each file that was finished, and what was found at the start, plus one.
    finished: [AtomicU32; FILES * JOBS],
    found: [AtomicU32; FILES * JOBS],
}

static REPORT: Report = Report {
    mark: *b"oxi card test 1\0",
    millis: AtomicU32::new(0),
    ready: AtomicU32::new(0),
    unread: AtomicU32::new(0),
    saved: AtomicU32::new(0),
    right: AtomicU32::new(0),
    wrong: AtomicU32::new(0),
    gone: AtomicU32::new(0),
    full: AtomicU32::new(0),
    others: AtomicU32::new(0),
    last: AtomicU32::new(0),
    copied: AtomicU32::new(0),
    is_copied: AtomicU32::new(0),
    is_cut: AtomicU32::new(0),
    cuts: AtomicU32::new(0),
    speeds: [const { AtomicU32::new(0) }; 12],
    finished: [const { AtomicU32::new(0) }; FILES * JOBS],
    found: [const { AtomicU32::new(0) }; FILES * JOBS],
};

/// Whom the interface tells what the person does. Nobody does a job here, and nothing is written.
#[inline(never)]
fn around(shared: &'static Shared, keeper: &'static card::Keeper, identity: &Identity) -> Around {
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    let settings = Keepers {
        store,
        choices: defmt::unwrap!(cortex_m::singleton!(: Choices = Choices::new(store))),
        country: defmt::unwrap!(cortex_m::singleton!(: Country = Country::new(identity.region))),
    };
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let shelves = Shelves::start(arena, &made::MANIFEST);
    let place = defmt::unwrap!(beside!(Shell<App>, arena));
    Around {
        shell: interface::shell(place, App::begin(Rooms(shelves)), store),
        foreman: defmt::unwrap!(cortex_m::singleton!(: Foreman = Foreman::new())),
        settings,
        keeper,
        roles: presence::roles(shared, identity, arena),
        shelves,
        slot: platform::rooms::Slot::new(keeper),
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

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let first = begin(board.card, shared, board.identity, board.display, board.keys);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(first));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(
    card: board::Card,
    shared: &'static Shared,
    identity: Identity,
    display: display::Wires,
    keys: keys::Wires,
) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    let keeper = keeper(card, shared);
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    // Not Bluetooth and the modules on the header: the files here take their room, and what they leave is for the stack.
    tasks.spawn(defmt::unwrap!(count(keeper)));
    tasks.spawn(defmt::unwrap!(go_through(keeper, shared)));
    let around = around(shared, keeper, &identity);
    tasks.spawn(defmt::unwrap!(platform::rooms::run(around.shelves, keeper)));
    let wires = interface::Wires { display, panel: identity.panel, bus: &shared.display_and_card, keys };
    tasks.spawn(defmt::unwrap!(interface::run(wires, around)));
}

#[embassy_executor::task]
async fn count(keeper: &'static card::Keeper) {
    let mut listener = defmt::unwrap!(keeper.listen());
    loop {
        match listener.next().await {
            Seen::Ready { serial } => {
                platform::trash::tell(serial, false);
                add(&REPORT.ready);
            }
            Seen::Bad(_) => add(&REPORT.unread),
            _ => {}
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
        Error::Full => add(&REPORT.full),
        _ => {
            add(&REPORT.others);
            REPORT.last.store(error as u32 + 1, Relaxed);
        }
    }
}

/// What was there at the start, the files that the other firmware left, and then the jobs.
#[embassy_executor::task]
async fn go_through(keeper: &'static card::Keeper, shared: &'static Shared) {
    // A card that is pulled out here is asked again.
    while let Err(error) = prepare(keeper).await {
        note(error);
        Timer::after_millis(50).await;
    }
    // SAFETY: only here, while the keeper lends its files and so does nothing with the slot.
    let socket = card::socket(unsafe { PC10::steal() }, shared);
    embassy_futures::join::join3(work(keeper, 0), work(keeper, 1), cut_power(keeper, socket)).await;
}

async fn prepare(keeper: &card::Keeper) -> Result<(), Error> {
    let has_folder = match keeper.files().await.make_folder("oxi").await {
        Ok(()) => false,
        Err(Error::Exists) => true,
        Err(error) => return Err(error),
    };
    for file in 0..if has_folder { FILES * JOBS } else { 0 } {
        match read(keeper, file).await {
            Ok(version) => {
                REPORT.found[file].store(version + 1, Relaxed);
                REPORT.finished[file].store(version, Relaxed);
            }
            Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
    }
    copy(keeper).await?;
    if keeper.files().await.stat("measure").await.is_ok() {
        let mut at = REPORT.speeds.iter();
        let mut tell = |speed: oxiflipper_card::Speed| {
            if let Some(place) = at.next() {
                place.store(speed.bytes_per_second, Relaxed);
            }
        };
        keeper.measure(&mut [0; 1024], &mut tell).await?;
    }
    Ok(())
}

/// Copies every file of `given`, in short turns.
async fn copy(keeper: &card::Keeper) -> Result<(), Error> {
    match keeper.files().await.make_folder("copied").await {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(error),
    }
    REPORT.copied.store(0, Relaxed);
    let mut place = Place::START;
    let mut path = Path::new();
    loop {
        path.length = 0;
        let next = keeper
            .files()
            .await
            .list("given", place, &mut |entry| {
                if path.length > 0 {
                    return ControlFlow::Break(());
                }
                entry.name.letters().for_each(|letter| path.push(letter));
                ControlFlow::Continue(())
            })
            .await;
        let next = match next {
            Ok(next) => next,
            Err(Error::NotFound) => break,
            Err(error) => return Err(error),
        };
        if path.length > 0 {
            copy_one(keeper, path.get()).await?;
            add(&REPORT.copied);
        }
        match next {
            Some(next) => place = next,
            None => break,
        }
    }
    REPORT.is_copied.store(1, Relaxed);
    Ok(())
}

/// A path that fits any name here.
struct Path {
    bytes: [u8; 800],
    length: usize,
}

impl Path {
    const fn new() -> Self {
        Self { bytes: [0; 800], length: 0 }
    }

    fn push(&mut self, letter: char) {
        self.length += letter.encode_utf8(&mut self.bytes[self.length..]).len();
    }

    fn of(parts: [&str; 2]) -> Self {
        let mut path = Self::new();
        parts.into_iter().flat_map(str::chars).for_each(|letter| path.push(letter));
        path
    }

    fn get(&self) -> &str {
        defmt::unwrap!(core::str::from_utf8(&self.bytes[..self.length]).ok())
    }
}

async fn copy_one(keeper: &card::Keeper, name: &str) -> Result<(), Error> {
    let (from, to) = (Path::of(["given/", name]), Path::of(["copied/", name]));
    let mut files = keeper.files().await;
    let mut file = files.open(from.get()).await?;
    let mut save = files.save(to.get()).await?;
    let mut bytes = [0; 700];
    loop {
        let count = save.read(&mut file, save.size(), &mut bytes).await?;
        if count == 0 {
            return save.finish().await;
        }
        save.write(&bytes[..count]).await?;
    }
}

const HEAD: usize = 12;

/// What a file has at each place. It begins with its number, its version and its length.
fn byte(file: usize, version: u32, at: usize) -> u8 {
    (version.wrapping_mul(31).wrapping_add(file as u32 * 7) as usize).wrapping_add(at ^ (at >> 8)) as u8
}

fn head(file: usize, version: u32, length: usize) -> [u8; HEAD] {
    let mut head = [0; HEAD];
    for (part, value) in head.as_chunks_mut().0.iter_mut().zip([file as u32, version, length as u32]) {
        *part = value.to_le_bytes();
    }
    head
}

fn name(file: usize) -> Path {
    // It takes more than one entry of a folder.
    let mut name = Path::of(["oxi/", "a file with a longer name "]);
    name.push((b'a' + file as u8) as char);
    name
}

/// Reads a file of ours in short turns, and gives its version. Another job gets the card in between.
async fn read(keeper: &card::Keeper, number: usize) -> Result<u32, Error> {
    let mut file = keeper.files().await.open(name(number).get()).await?;
    let mut bytes = [0; 300];
    let mut at = 0;
    let (mut version, mut length) = (0, 0);
    let mut is_right = true;
    loop {
        let count = keeper.files().await.read(&mut file, at as u64, &mut bytes).await?;
        if at == 0 && count >= HEAD {
            let word = |n: usize| u32::from_le_bytes([bytes[n], bytes[n + 1], bytes[n + 2], bytes[n + 3]]);
            (version, length) = (word(4), word(8) as usize);
            is_right &= word(0) == number as u32;
        }
        let start = if at == 0 { HEAD.min(count) } else { 0 };
        is_right &= (start..count).all(|n| bytes[n] == byte(number, version, at + n));
        at += count;
        if count == 0 {
            break;
        }
    }
    if is_right && at == length && at >= HEAD {
        add(&REPORT.right);
        Ok(version)
    } else {
        add(&REPORT.wrong);
        Ok(0)
    }
}

async fn save(keeper: &card::Keeper, number: usize, version: u32, length: usize) -> Result<(), Error> {
    let name = name(number);
    let mut files = keeper.files().await;
    let mut save = files.save(name.get()).await?;
    save.write(&head(number, version, length)).await?;
    let mut bytes = [0; 1100];
    let mut at = HEAD;
    while at < length {
        let count = (length - at).min(bytes.len());
        bytes[..count].iter_mut().enumerate().for_each(|(n, into)| *into = byte(number, version, at + n));
        save.write(&bytes[..count]).await?;
        at += count;
    }
    save.finish().await
}

/// Saves, reads and moves its own files, and always knows what has to be in them.
async fn work(keeper: &card::Keeper, job: usize) {
    let mut random = 0x2545_f491_u32 ^ (job as u32 + 1).wrapping_mul(0x9e37_79b9);
    let mut next = |limit: u32| {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random % limit
    };
    loop {
        REPORT.millis.store(Instant::now().as_millis() as u32, Relaxed);
        let number = job * FILES + next(FILES as u32) as usize;
        let result = if next(3) > 0 {
            let version = REPORT.finished[number].load(Relaxed) + 1;
            let result = save(keeper, number, version, HEAD + next(20_000) as usize).await;
            if result.is_ok() {
                REPORT.finished[number].store(version, Relaxed);
                add(&REPORT.saved);
            }
            result
        } else {
            match read(keeper, number).await {
                // A save whose end was not heard can be there all the same.
                Ok(version) if (0..=1).contains(&version.wrapping_sub(REPORT.finished[number].load(Relaxed))) => {
                    REPORT.finished[number].store(version, Relaxed);
                    Ok(())
                }
                Ok(_) => {
                    add(&REPORT.wrong);
                    Ok(())
                }
                Err(Error::NotFound) if REPORT.finished[number].load(Relaxed) == 0 => Ok(()),
                result => result.map(|_| ()),
            }
        };
        if let Err(error) = result {
            note(error);
            Timer::after_millis(100).await;
        }
    }
}

/// Takes the power from the card every few seconds, as if it hung. Nobody has its files meanwhile.
async fn cut_power(keeper: &card::Keeper, mut socket: card::Socket) {
    loop {
        Timer::after_secs(5).await;
        let _files = keeper.files().await;
        REPORT.is_cut.store(1, Relaxed);
        socket.power_cycle().await;
        REPORT.is_cut.store(0, Relaxed);
        add(&REPORT.cuts);
    }
}
