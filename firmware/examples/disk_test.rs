// SPDX-License-Identifier: GPL-3.0-only

//! The firmware without Bluetooth and modules, and with it a file of the card that is a disk of the computer.
//! scripts/usb-test/disk.py plays that computer in the emulator. A packet of one letter to the command line asks for
//! something, and another one asks how it went. While the disk is there, a job at another desk tries to get its file.
//! What the disk does is a piece, which comes from the card each time.
//!
//! It formats a card that has no file system, so it must not run on a device whose card somebody needs.

#![allow(dead_code, reason = "the board needs every driver, and few of them have a job here")]
#![no_std]
#![no_main]

use core::{
    cell::{Cell, RefCell},
    fmt::Write as _,
    future::pending,
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::Timer;
use heapless::String;
use oxiflipper_parts::charger::{self, ADDRESS, STATE};
use oxiflipper_ports::{
    Card, Files, Folder, Path, Permit, Stop,
    disk::{Image, State, lend},
};
use oxiflipper_storage::Error;
use oxiflipper_usb::{Gone, Serial};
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
#[path = "../src/errand.rs"]
mod errand;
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
#[path = "../src/platform"]
mod platform {
    pub mod at_cable;
    pub mod cable;
    pub mod card;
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
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use board::Board;
use placed::Placed;
use platform::{
    at_cable::{AtCable, at_cable},
    cable::{Guest, Role, Stage, Users},
};
use ports::{clock::Ticking, disk::DiskRole, files::OwnDesk};
use shared::Shared;

const NAME: Option<&str> = Some("usbmom-1");
const FOLDER: Folder = Folder::new("apps_data/mass_storage");
const SIZE: u64 = 4 << 20;
/// How much the computer has written when the person presses Back.
const ENOUGH: u64 = 64 << 10;

at_cable! {
    DiskCode, "disk-at-cable.piece", DiskRole, owns "crates/usb/src/disk.rs";
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// What all of it shares.
struct Bench {
    users: Users,
    wish: Signal<NoopRawMutex, Wish>,
    /// How the last wish went.
    end: RefCell<String<64>>,
    /// How often another desk was told that the file is in use, and how often anything else.
    in_use: Cell<u32>,
    others: Cell<u32>,
    /// How much of the arena the disk took.
    took: Cell<usize>,
}

#[derive(Clone, Copy)]
enum Wish {
    MakeImage,
    Lend {
        is_read_only: bool,
        /// The person presses Back while the computer writes.
        goes_back: bool,
    },
}

/// The person, who is not here.
struct Asked;

impl Permit for Asked {}

struct CommandLine(&'static Bench);

struct Parts {
    shared: &'static Shared,
    card: board::Card,
}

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
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(Parts { shared, card: board.card })));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    let Parts { shared, card } = parts;
    let keeper = card_keeper(card, shared);
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let arena: &Arena = defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let bench: &Bench = defmt::unwrap!(singleton!(: Bench = Bench {
        users: Users::new(),
        wish: Signal::new(),
        end: RefCell::new(String::new()),
        in_use: Cell::new(0),
        others: Cell::new(0),
        took: Cell::new(0),
    }));
    let usual: &CommandLine = defmt::unwrap!(singleton!(: CommandLine = CommandLine(bench)));
    let disk: &DiskRole = defmt::unwrap!(singleton!(: DiskRole = DiskRole::new(keeper, NAME)));
    let disk: &AtCable<DiskCode, DiskRole> =
        defmt::unwrap!(singleton!(: AtCable<DiskCode, DiskRole> = AtCable::new(disk, keeper)));

    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let desks = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(platform::cable::run(&bench.users, &shared.cable, arena, usual)));
    tasks.spawn(defmt::unwrap!(look_at_the_cable(bench, shared)));

    if keeper.files().await.system().is_none() {
        defmt::unwrap!(keeper.format(&mut |_| {}).await.ok());
    }
    tasks.spawn(defmt::unwrap!(jobs(bench, disk, desks.front, desks.asked, arena)));
}

#[embassy_executor::task]
async fn look_at_the_cable(bench: &'static Bench, shared: &'static Shared) {
    loop {
        if let Ok(state) = shared.bus.read(ADDRESS, STATE).await {
            bench.users.plugged(charger::State::read(state).has_cable());
        }
        select(Timer::after_secs(2), bench.users.doubted()).await;
    }
}

impl Role for CommandLine {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || {
            usb::command_line(stage, NAME, async |port: &mut Serial<'_>, _: &Guest<'_>| {
                let _: Result<(), Gone> = answer(self.0, port).await;
            })
        })
    }
}

async fn answer(bench: &Bench, port: &mut Serial<'_>) -> Result<(), Gone> {
    let mut packet = [0; 64];
    loop {
        let length = port.reader.read(&mut packet).await?;
        let lend = |is_read_only, goes_back| Wish::Lend { is_read_only, goes_back };
        let wish = match &packet[..length] {
            b"m" => Wish::MakeImage,
            b"d" => lend(false, false),
            b"r" => lend(true, false),
            b"b" => lend(false, true),
            _ => {
                let mut answer = String::<64>::new();
                let (in_use, others, took) = (bench.in_use.get(), bench.others.get(), bench.took.get());
                let _: core::fmt::Result = write!(answer, "{} {in_use} {others} {took}", *bench.end.borrow());
                port.writer.write(answer.as_bytes()).await?;
                continue;
            }
        };
        port.writer.write(b"yes").await?;
        bench.wish.signal(wish);
    }
}

fn path(name: &str) -> Path<'_> {
    defmt::unwrap!(FOLDER.path(name).ok())
}

#[embassy_executor::task]
async fn jobs(
    bench: &'static Bench,
    role: &'static AtCable<DiskCode, DiskRole>,
    mut desk: OwnDesk,
    mut other: OwnDesk,
    arena: &'static Arena,
) {
    let mut port = role.of.port(&bench.users, &role.role);
    let all = arena.free();
    loop {
        let wish = bench.wish.wait().await;
        bench.end.borrow_mut().clear();
        let mut end = String::<64>::new();
        match wish {
            Wish::MakeImage => {
                let mut files = Files::new(desk.card());
                let made = files.create_image(path("a.img"), SIZE, 0x1234_5678).await;
                let _: core::fmt::Result = write!(end, "{made:?}");
            }
            Wish::Lend { is_read_only, goes_back } => {
                let image = Image { path: path("a.img"), is_read_only, identity: None };
                let (stop, is_out) = (Stop::new(), Cell::new(false));
                bench.in_use.set(0);
                bench.others.set(0);
                let mut tell = async |state| {
                    is_out.set(matches!(state, State::Out(_)));
                    if let State::Out(passed) = state {
                        bench.took.set(all - arena.free());
                        if goes_back && passed.written >= ENOUGH {
                            stop.stop();
                        }
                    }
                };
                let lent = lend(&mut port, &Asked, &image, true, &stop, &Ticking, &mut tell);
                let end_of_it = match select(lent, bother(bench, other.card(), &is_out)).await {
                    Either::First(end) => end,
                    Either::Second(()) => continue,
                };
                let _: core::fmt::Result = match end_of_it {
                    Ok(how) => write!(end, "{how:?}"),
                    Err(user) => write!(end, "user {}", user.as_str()),
                };
                // The file is everybody's at once. The card may be out.
                match Files::new(other.card()).open(path("a.img")).await {
                    Ok(_) | Err(Error::Gone) => {}
                    Err(_) => bench.others.set(bench.others.get() + 1),
                }
            }
        }
        // No spaces, which separate what is told.
        *bench.end.borrow_mut() = end.chars().map(|letter| if letter == ' ' { '-' } else { letter }).collect();
    }
}

/// Wants the file in every way that there is, while the computer has it. Only at the beginning: `is_out` is a moment late
/// at the end, and then the file would really be deleted.
async fn bother(bench: &Bench, card: &dyn Card, is_out: &Cell<bool>) {
    const TIMES: usize = 5;

    let mut files = Files::new(card);
    while !is_out.get() {
        Timer::after_millis(50).await;
    }
    for _ in 0..TIMES {
        let results = [
            files.open(path("a.img")).await.map(drop),
            files.delete(path("a.img")).await,
            files.rename(path("a.img"), path("b.img")).await,
            files.save(path("a.img")).await.map(drop),
        ];
        for result in results {
            match result {
                Err(Error::InUse) => bench.in_use.set(bench.in_use.get() + 1),
                // The card was pulled out meanwhile.
                Err(Error::Gone) => {}
                _ => bench.others.set(bench.others.get() + 1),
            }
        }
        Timer::after_millis(50).await;
    }
    pending().await
}
