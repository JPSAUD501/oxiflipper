// SPDX-License-Identifier: GPL-3.0-only

//! The device as a whole, over several starts: what it says of itself and of its card, a format, a restart while a file is
//! saved, an end where every part hangs, an erase of everything, and turning off. It is the firmware without its screens.
//! scripts/whole-test/run.py runs it in the emulator, pulls the cable, and says if everything held.
//!
//! It erases the card and the settings. It must not run on a device that somebody uses.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{fmt, future::pending, mem::MaybeUninit, ptr::addr_of_mut};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::join::join;
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Instant, Timer};
use oxiflipper_choices::AFTER_RESET;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{
    Files, Folder, Path, Permit,
    machine::{Ask, CardFacts, CardIs, Erase, Speeds, Start, Told, Trouble, Whole},
};
use oxiflipper_services::{
    Text,
    calendar::{Stamp, seconds},
};
use oxiflipper_storage::{Error, Info};
use oxiflipper_ui::{self as ui, Erased, LockRecord};
use oxiflipper_whole::{Kind, Wiped};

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
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use beside::beyond;
use board::Board;
use platform::ending;
use ports::{
    files::Desks,
    machine::{self, Machine},
    store::{self, Store, table::SETTINGS},
};
use shared::Shared;

const ROOM: usize = 4096;

/// What run.py finds in the memory, by its mark. The order is the one there. It stays there over a restart.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    length: u32,
    /// A line for each thing that held or did not. The last one is what run.py is to do.
    said: [u8; ROOM],
    /// How often this started.
    starts: u32,
    /// When the device was told to end last, in seconds since 2000.
    asked: u32,
}

const MARK: [u8; 16] = *b"oxi whole test 1";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

impl Report {
    /// It is for one caller.
    #[inline(never)]
    fn open() -> &'static mut Self {
        // SAFETY: nothing else has it, this runs once in each start, and any bits are a report.
        let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
        if report.mark != MARK {
            (report.mark, report.length, report.starts, report.asked) = (MARK, 0, 0, 0);
        }
        report.starts += 1;
        report
    }

    fn say(&mut self, text: fmt::Arguments<'_>) {
        let text = Text::<160>::from_format(format_args!("{text}\n"));
        let room = &mut self.said[self.length as usize..];
        let length = text.as_str().len().min(room.len());
        room[..length].copy_from_slice(&text.as_str().as_bytes()[..length]);
        self.length += length as u32;
    }

    fn check(&mut self, what: &str, holds: bool) {
        self.say(format_args!("{} {what}", if holds { "ok" } else { "BAD" }));
    }

    fn same<T: PartialEq + fmt::Debug>(&mut self, what: &str, got: T, wanted: T) {
        if got == wanted {
            self.check(what, true);
        } else {
            self.say(format_args!("BAD {what}: {got:?}"));
        }
    }

    /// Now somebody tells the device to end.
    fn ends_now(&mut self) {
        self.asked = seconds(calendar::now()).unwrap_or_default();
    }

    /// In seconds.
    fn since_the_end(&self) -> u32 {
        seconds(calendar::now()).unwrap_or_default().saturating_sub(self.asked)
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
    identity: Identity,
    mailbox: Peri<'static, IPCC>,
}

/// As in the firmware: no task runs before what this has on the stack is gone.
#[inline(never)]
fn start() {
    let parts = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

#[inline(never)]
fn take_apart() -> Parts {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    Parts { shared, card: board.card, identity: board.identity, mailbox: board.mailbox }
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn store(shared: &'static Shared, arena: &'static Arena) -> &'static Store {
    defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, identity, mailbox } = parts;
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    let keeper = card_keeper(card, shared, arena);
    let store = store(shared, arena);
    let machine: &Machine = defmt::unwrap!(
        cortex_m::singleton!(: Machine = Machine::new(identity, store, keeper, shared.bluetooth, arena, shared))
    );
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(bluetooth::run(mailbox, &shared.second_core, &shared.random, shared.bluetooth)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    tasks.spawn(defmt::unwrap!(ending::run(store, keeper, shared)));
    let desks = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    tasks.spawn(defmt::unwrap!(walk(tasks, shared, store, machine, desks)));
}

/// The person who runs this said yes to all of it.
struct Yes;
impl Permit for Yes {}

const KEPT: &[u8] = b"what the person set";
const LATER: &[u8] = b"what came with the end";
const DATE: Stamp = Stamp { year: 2031, month: 5, day: 4, hour: 3, minute: 2, second: 1 };
const FOLDER: Folder = Folder::new("oxi");
/// As much as the slow job saves.
const WHOLE: usize = 10 * 100;

fn path(name: &'static str) -> Path<'static> {
    defmt::unwrap!(FOLDER.path(name).ok())
}

#[embassy_executor::task]
async fn walk(tasks: Spawner, shared: &'static Shared, store: &'static Store, machine: &'static Machine, desks: Desks) {
    let report = Report::open();
    let whole = Whole::new(machine);
    let Desks { mut front, asked, mut device, .. } = desks;
    match report.starts {
        1 => {
            look_around(report, machine, &whole).await;
            take_out_and_format(report, &whole).await;
            report.check("a setting is taken", store.keep(&SETTINGS, KEPT).is_ok());
            tasks.spawn(defmt::unwrap!(save_slowly(asked, store)));
            Timer::after_millis(500).await;
            report.ends_now();
            _ = whole.ask(Ask::Restart(Start::Again), &mut |_, _| {}).await;
        }
        2 => {
            let mut setting = [0; 64];
            let length = store.read(&SETTINGS, &mut setting).unwrap_or_default();
            report.check("what a job set as it ended is kept", &setting[..length] == LATER);
            card(&whole).await;
            let saved = Files::new(front.card()).stat(path("slow.txt")).await;
            report.same("the file of that job is whole", saved.map(|info| info.size), Ok(WHOLE as u64));
            report.check("nothing was erased", is_whole());
            let took = report.since_the_end();
            report.check("it took no longer than it needed", took <= 5);

            tasks.spawn(defmt::unwrap!(hang(asked, shared, store)));
            Timer::after_millis(500).await;
            report.ends_now();
            power::turn_off();
        }
        3 => {
            // Only a radio that never rests makes it start again by itself.
            let took = report.since_the_end();
            report.say(format_args!(
                "{} everything hung for {took} s",
                if (8..=14).contains(&took) { "ok" } else { "BAD" }
            ));
            card(&whole).await;
            let mut files = Files::new(front.card());
            report.check("a file can be saved", save(&mut files, path("gone.txt")).await.is_ok());
            _ = whole.erase(&Yes, Erase::Everything, &mut |_, _| {}).await;
        }
        4 => {
            let mut record = [0; LockRecord::SIZE];
            let found = store.find_lock(&mut record).ok().flatten();
            let record = found.and_then(|length| LockRecord::from_bytes(&record[..length]).ok());
            let is_open = record.is_some_and(|record| record.code.is_none() && !record.is_locked);
            report.check("the device is open", is_open);
            report.same("everything was erased", record.map(|record| record.erase), Some(ui::Erase::Over(Erased::All)));
            report.check("nothing was left halfway", is_whole());
            let mut setting = [0; 128];
            let length = store.read(&SETTINGS, &mut setting).unwrap_or_default();
            report.check("no setting is left, and those of a card do not come", &setting[..length] == AFTER_RESET);
            report.check("the date goes on", calendar::now().year == DATE.year);
            card(&whole).await;
            let gone: Result<Info, Error> = Files::new(device.card()).stat(path("gone.txt")).await;
            report.check("no file is left", matches!(gone, Err(Error::NotFound)));
            turn_off_while_it_formats(report, &whole).await;
        }
        starts => report.say(format_args!("BAD it started {starts} times")),
    }
    pending().await
}

/// No erase was cut.
fn is_whole() -> bool {
    Wiped::read(calendar::kept(Wiped::WORD)).is_none()
}

async fn card(whole: &Whole<'_>) -> Option<CardFacts> {
    for _ in 0..100 {
        if let Ok(Told::Card(CardIs::InUse(card))) = whole.ask(Ask::Card, &mut |_, _| {}).await {
            return Some(card);
        }
        Timer::after_millis(100).await;
    }
    None
}

async fn look_around(report: &mut Report, machine: &Machine, whole: &Whole<'_>) {
    let nothing = &mut |_, _| {};
    let Some(card) = card(whole).await else { return report.check("the card is there", false) };
    report.say(format_args!("   {:?} {} by {:?}, {} KB", card.name, card.format.as_str(), card.maker, card.kilobytes));
    report.check("the card has room", card.kilobytes > 0 && card.free_kilobytes <= card.kilobytes);
    // The gauge has to learn its battery first, and the second core has to start.
    for _ in 0..200 {
        if matches!(whole.ask(Ask::Power, nothing).await, Ok(Told::Power(Some(_)))) {
            break;
        }
        Timer::after_millis(100).await;
    }
    match whole.ask(Ask::Power, nothing).await {
        Ok(Told::Power(Some(power))) => {
            report.say(format_args!("   {} %, {} mV", power.percent, power.millivolts));
            report.check("the cable is in", power.charger.is_some());
        }
        other => report.same("the battery is there", other, Ok(Told::Power(None))),
    }
    let Ok(Told::Facts(facts)) = whole.ask(Ask::Facts, nothing).await else { return report.check("facts", false) };
    report.say(format_args!("   {:?} {:?} {:?} {:?}", facts.name, facts.hardware, facts.region, facts.serial));
    report.say(format_args!("   {:?} {:?} {:?}", facts.api, facts.radio, facts.made));
    report.check("it knows itself", !facts.name.as_str().is_empty() && !facts.radio.as_str().is_empty());
    report.check("the arena is free", facts.apps_free_kilobytes > 100);
    let chip = oxiflipper_ports::machine::Machine::chip(machine);
    report.check("its radio stack is behind our pages", chip.radio.is_some() && chip.end > 200);

    let done = whole.ask(Ask::SetDate(DATE), nothing).await;
    report.check("the date can be set", done == Ok(Told::Done) && calendar::now().minute == DATE.minute);
    let mut steps = 0;
    let speeds = whole.ask(Ask::Measure, &mut |_, _| steps += 1).await;
    let is_right =
        matches!(speeds, Ok(Told::Speeds(Speeds(all))) if all.iter().all(|each| each.read > 0 && each.written > 0));
    report.check("the card is measured", is_right && steps > 0);
}

async fn take_out_and_format(report: &mut Report, whole: &Whole<'_>) {
    let nothing = &mut |_, _| {};
    let released = Ok(Told::Card(CardIs::Released { is_power_needed: false }));
    report.same("the card is let go", whole.ask(Ask::Release, nothing).await, released.clone());
    report.same("and it says so", whole.ask(Ask::Card, nothing).await, released);
    let Ok(Told::Card(CardIs::InUse(card))) = whole.ask(Ask::TakeBack, nothing).await else {
        return report.check("the same card again", false);
    };
    let other = Erase::Card { serial: Some(!card.serial) };
    report.same("another card is not erased", whole.erase(&Yes, other, nothing).await, Err(Trouble::OtherCard));
    let mut far = 0;
    let this = Erase::Card { serial: Some(card.serial) };
    let told = whole.erase(&Yes, this, &mut |done, _| far = far.max(done)).await;
    report.check("this one is", matches!(told, Ok(Told::Card(CardIs::InUse(_)))) && far > 0);
}

async fn save(files: &mut Files<'_>, path: Path<'_>) -> Result<(), Error> {
    let mut saving = files.save(path).await?;
    saving.write(b"text").await?;
    saving.finish().await
}

/// A job that hears of the end while it saves. It finishes, and sets something.
#[embassy_executor::task]
async fn save_slowly(desk: ports::files::OwnDesk, store: &'static Store) {
    let mut desk = desk;
    let Some(_working) = ending::begin(Kind::Job) else { return };
    let mut files = Files::new(desk.card());
    let Ok(mut saving) = files.save(path("slow.txt")).await else { return };
    _ = saving.write(&[b'a'; WHOLE / 2]).await;
    ending::begun().await;
    _ = saving.write(&[b'b'; WHOLE / 2]).await;
    _ = saving.finish().await;
    _ = store.keep(&SETTINGS, LATER);
}

/// It never hears of anything, and keeps all that the end wants.
#[embassy_executor::task]
async fn hang(desk: ports::files::OwnDesk, shared: &'static Shared, store: &'static Store) {
    let mut desk = desk;
    let _working = (ending::begin(Kind::Job), ending::begin(Kind::Guest));
    let _bench = shared.bench.take().await;
    let _still = store.hold_still();
    _ = store.keep(&SETTINGS, KEPT);
    let mut files = Files::new(desk.card());
    let _saving = files.save(path("hangs.txt")).await;
    pending::<()>().await;
}

/// What cannot stop halfway ends first. With the cable in the device stays on after that, and goes off without it.
async fn turn_off_while_it_formats(report: &mut Report, whole: &Whole<'_>) {
    let Some(card) = card(whole).await else { return report.check("the card is there again", false) };
    let mut was_told = false;
    let format = async {
        let told = whole
            .erase(&Yes, Erase::Card { serial: Some(card.serial) }, &mut |_, _| {
                if !was_told {
                    was_told = true;
                    power::turn_off();
                }
            })
            .await;
        (matches!(told, Ok(Told::Card(CardIs::InUse(_)))), power::is_cut())
    };
    let over = async {
        let start = Instant::now();
        while !power::is_cut() && start.elapsed().as_secs() < 30 {
            Timer::after_millis(20).await;
        }
        power::is_cut()
    };
    let ((is_whole, was_over), is_over) = join(format, over).await;
    report.check("a format ends before the device does", is_whole && was_told && !was_over);
    report.check("a cable keeps it on", is_over);
    report.check("nothing begins any more", ending::begin(Kind::Job).is_none());
    Timer::after_secs(2).await;
    report.say(format_args!("now without the cable"));
}
