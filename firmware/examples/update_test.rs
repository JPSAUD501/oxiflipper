// SPDX-License-Identifier: GPL-3.0-only

//! Updates as the person has them: at each start it says how the last one ended, once, then what speaks against each package
//! on the card, and then OK on the device installs one of them. It is the firmware without its screens, behind the
//! resident part. `cargo bundle --example update_test` makes a package of it, and scripts/update-test/run.py puts that on a
//! card with others that must be refused, and walks through it in the emulator.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    cell::Cell,
    fmt,
    mem::MaybeUninit,
    ptr::addr_of_mut,
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Instant, Timer};
use oxiflipper_design::Key;
use oxiflipper_packages::{Agreed, OnCard, Outcome, Own, RadioStack, Walk, Weighed, Yes};
use oxiflipper_parts::{identity::Identity, keys::KEYS};
use oxiflipper_ports::{Chosen, Permit, Slot};
use oxiflipper_services::Text;
use oxiflipper_updating::Reader;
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
#[path = "../src/log.rs"]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod condition;
    pub mod ending;
    pub mod factory_keys;
    pub mod roles;
}
#[path = "../src/ports"]
mod ports {
    pub mod battery;
    pub mod built;
    pub mod clock;
    pub mod files;
    pub mod links;
    pub mod machine;
    pub mod store;
    pub mod update;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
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
#[path = "../src/signals/mod.rs"]
mod signals;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/trial.rs"]
mod trial;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use board::Board;
use keys::Keys;
use platform::ending;
use ports::{
    files::{Desks, OwnDesk},
    machine::{self, Machine},
    store::{self, Store},
    update::Updates,
};
use shared::Shared;
use trial::Trial;

const ROOM: usize = 4096;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    length: u32,
    said: [u8; ROOM],
}

const MARK: [u8; 16] = *b"oxi updatetest 1";
/// run.py changes this in the older one of two.
#[used]
static WHICH: [u8; 13] = *b"the newer one";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

impl Report {
    /// It is for one caller.
    #[inline(never)]
    fn open() -> &'static mut Self {
        // SAFETY: nothing else has it, this runs once in each start, and any bits are a report.
        let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
        report.length = 0;
        report.mark = MARK;
        report
    }

    fn say(&mut self, text: fmt::Arguments<'_>) {
        let text = Text::<256>::from_format(format_args!("{text}\n"));
        let room = &mut self.said[self.length as usize..];
        let length = text.as_str().len().min(room.len());
        room[..length].copy_from_slice(&text.as_str().as_bytes()[..length]);
        self.length += length as u32;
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
    keeper: &'static card::Keeper,
    identity: Identity,
    mailbox: Peri<'static, IPCC>,
    keys: keys::Wires,
}

#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let keeper: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    let parts = Parts { shared, keeper, identity: board.identity, mailbox: board.mailbox, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, keeper, identity, mailbox, keys } = parts;
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&shared.flash, &shared.second_core)));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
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
    let Desks { front, .. } = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    tasks.spawn(defmt::unwrap!(walk(Keys::new(keys), machine, store, arena, front)));
}

/// OK, pressed on the device after it said what speaks against the package.
struct Pressed;
impl Permit for Pressed {}

/// The package that OK installs, and the one after it that Right does.
const NEW: &str = "update/new/update.fuf";
const OPTIONS: &str = "update/options/update.fuf";

/// Nobody sets anything while this runs, so the store has all of it.
struct Settled;

impl Chosen for Settled {
    fn keep_now(&self) {}

    fn poll_kept(&self, _: &mut Context<'_>) -> Poll<()> {
        Poll::Ready(())
    }

    fn restored(&self) {}
}

#[embassy_executor::task]
async fn walk(keys: Keys, machine: &'static Machine, store: &'static Store, arena: &'static Arena, front: OwnDesk) {
    let (mut front, report) = (front, Report::open());
    let updates = Updates::new(machine, Own { store, chosen: &Settled }, arena);
    // SAFETY: it is a static of this program, and always there to read.
    let which = unsafe { (&raw const WHICH).read_volatile() };
    report.say(format_args!("this is {}", str::from_utf8(&which).unwrap_or_default()));
    let mut trial = Trial::default();
    trial.shows(Instant::now());
    let card = front.card();
    // The card has to start first.
    while Slot::new(card).mount().await.is_err() {
        Timer::after_millis(50).await;
    }
    match updates.untold(card).await {
        Ok(Some(last)) => {
            let asked = last.asked.as_ref();
            let reason = last.problem.map_or("nothing", |problem| problem.reason.name());
            report.say(format_args!(
                "told {} of {}, {reason} was wrong, asked from {}",
                last.result.map_or("?", Outcome::name),
                last.folder.as_str(),
                asked.map_or("nowhere", |asked| asked.from.as_str()),
            ));
        }
        Ok(None) => report.say(format_args!("nothing to tell")),
        Err(error) => report.say(format_args!("BAD {error:?}")),
    }
    if let Err(error) = updates.told(card).await {
        report.say(format_args!("BAD {error:?}"));
    }
    // The gauge and the second core take a while to say anything.
    while updates.ports(card).battery.charge().percent.is_none()
        || oxiflipper_ports::machine::Machine::chip(machine).radio.is_none()
    {
        trial.goes_on(Instant::now());
        Timer::after_millis(50).await;
    }
    let mut weighed = [None, None];
    let mut packages = Walk::START;
    loop {
        let place = match packages.next(&mut OnCard::new(card, None)).await {
            Ok(None) => break,
            Ok(Some(None)) => continue,
            Ok(Some(Some(place))) => place,
            Err(error) => {
                report.say(format_args!("BAD {error:?}"));
                break;
            }
        };
        let told = Cell::new(0);
        match updates.weigh(card, &place, &|done, _| told.set(told.get().max(done))).await {
            Ok(one) => {
                describe(report, &one);
                if let Some(at) = [NEW, OPTIONS].iter().position(|name| *name == place.as_str()) {
                    weighed[at] = Some(one);
                }
            }
            Err(error) => report.say(format_args!("BAD {} {error:?}", place.as_str())),
        }
        trial.goes_on(Instant::now());
    }
    report.say(format_args!("{} KB of the arena are free", arena.free() / 1024));
    report.say(format_args!("ready"));
    // OK is a yes to a package that nobody signed. That to other option bytes it does not have, and says so.
    let agreed = Agreed { unsigned: true, other_options: false };
    let mut was = keys.closed();
    loop {
        Timer::after_millis(20).await;
        trial.goes_on(Instant::now());
        let closed = keys.closed();
        let pressed = [Key::Ok, Key::Right].map(|key| (closed & !was) & bit(key) != 0);
        was = closed;
        for one in pressed.iter().zip(&weighed).filter_map(|(is_pressed, one)| one.as_ref().filter(|_| *is_pressed)) {
            report.say(format_args!("asks for {}", one.package.folder()));
            let yes = Yes { permit: &Pressed, agreed, by_program: false, reader: Reader::default() };
            let stayed = updates.hand_over(card, one, yes).await;
            report.say(format_args!("stayed, {stayed:?}"));
        }
    }
}

fn bit(key: Key) -> u8 {
    KEYS.iter().position(|each| *each == key).map_or(0, |at| 1 << at)
}

fn describe(report: &mut Report, one: &Weighed) {
    let against = &one.against;
    let (reason, part) = against
        .problem
        .map_or(("", ""), |problem| (problem.reason.name(), problem.part.map_or("", oxiflipper_update::Part::name)));
    let radio = match one.radio {
        RadioStack::AsItIs => "",
        RadioStack::Stays { there: Some(_), .. } => " radio-stays",
        RadioStack::Stays { there: None, .. } => " radio-unknown",
    };
    report.say(format_args!(
        "{}: {reason} {part}{}{}{}{radio}",
        one.package.folder(),
        if against.battery.is_some() { " battery" } else { "" },
        if against.has_other_options { " options" } else { "" },
        if against.has_no_updater { " no-updater" } else { "" },
    ));
}
