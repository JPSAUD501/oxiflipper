// SPDX-License-Identifier: GPL-3.0-only

//! The battery, the cable, the date and the log for several at once, and what the battery and the alarms say over the
//! screens. It says what it waits for, scripts/power-test/run.py makes that happen in the emulator, and it writes down
//! whether each thing came. It is the firmware without its display and its keys.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    fmt,
    mem::MaybeUninit,
    ptr::addr_of_mut,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::join::join3;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::{Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Action, Content, Frame, Icon, Key, Message, Picture, View};
use oxiflipper_ports::{self as port, log::LONGEST};
use oxiflipper_services::{
    Text,
    alarm::{Alarm, COUNT, Days},
    battery::Notice,
    calendar::Stamp,
    log::{Level, Read},
};
use oxiflipper_ui::{
    Arrival, Guest, Language, Rank, Settings, Shell, Shown,
    settings::{Clock, LockAfter},
};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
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
#[path = "../src/platform"]
mod platform {
    pub mod condition;
    pub mod notices;
}
#[path = "../src/ports"]
mod ports {
    pub mod battery;
    pub mod clock;
    pub mod log;
}
#[path = "../src/placed.rs"]
mod placed;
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
#[path = "../src/stand.rs"]
mod stand;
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
use platform::{
    condition,
    notices::{Guests, Notices},
};
use rooms::{Rooms, Shelves};
use shared::Shared;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    length: u32,
    /// A line for each thing that came or did not, and for each thing that run.py is to do.
    said: [u8; 2048],
}

const MARK: [u8; 16] = *b"oxi power test 1";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

struct Pen(&'static mut Report);

impl Pen {
    fn say(&mut self, text: fmt::Arguments<'_>) {
        let text = Text::<120>::from_format(format_args!("{text}\n"));
        let room = &mut self.0.said[self.0.length as usize..];
        let length = text.as_str().len().min(room.len());
        room[..length].copy_from_slice(&text.as_str().as_bytes()[..length]);
        self.0.length += length as u32;
    }

    fn check(&mut self, what: &str, holds: bool) {
        self.say(format_args!("{} {what}", if holds { "ok" } else { "BAD" }));
    }
}

/// A screen of one of the notices, as an area has them.
struct Made(&'static str);

static LOW: Made = Made("battery.low");
static EMPTY: Made = Made("battery.empty");
static ALARM: Made = Made("alarm");

/// The one that was drawn last, and what it is about.
static DRAWN: CriticalSectionMutex<(&'static str, Text<16>)> = CriticalSectionMutex::new(("", Text::EMPTY));

impl Guest for Made {
    fn area(&self) -> &'static str {
        "test"
    }

    fn rank(&self) -> Rank {
        if self.0 == ALARM.0 { Rank::Alarm } else { Rank::Notice }
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, _: Language) {
        let about = Text::from_format(format_args!("{}{}", arrival.number, arrival.thing.as_str()));
        DRAWN.lock(|drawn| *drawn = (self.0, about));
        let content = Message { picture: Picture::Icon(Icon::Warning), heading: self.0, body: "", progress: None };
        let action = Some(Action::press("Yes").commits());
        to.view(self.0, &View { action, back: Some("No"), ..View::new("Test", Content::Message(content)) });
    }

    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
    }
}

struct Device {
    shell: &'static mut Shell<System<Rooms>>,
    notices: Notices,
    /// The notice that is on.
    on: &'static str,
    pen: Pen,
}

impl Device {
    /// One turn of the loop that the firmware has for its screens.
    async fn turn(&mut self) {
        Timer::after_millis(20).await;
        self.shell.condition = Some(condition::now(&Clock::default()));
        self.notices.look(self.shell);
        self.shell.tick(millis());
        DRAWN.lock(|drawn| drawn.0 = "");
        if self.shell.show_on(&mut Frame::new()) {
            self.on = DRAWN.lock(|drawn| drawn.0);
        }
    }

    async fn wait(&mut self, what: &str, seconds: u32, holds: impl Fn(&Self) -> bool) {
        let start = millis();
        while !holds(self) && millis() - start < seconds * 1000 {
            self.turn().await;
        }
        let holds = holds(self);
        self.pen.check(what, holds);
    }

    async fn press(&mut self, key: Key) {
        // A key that comes with the screen is not for it.
        for _ in 0..75 {
            self.turn().await;
        }
        self.shell.down(key, millis());
        self.turn().await;
        self.shell.up(key, millis());
    }
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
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

#[inline(never)]
fn start() {
    let board = board::Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    for (cables, lines) in CABLES.iter().zip(&LINES) {
        tasks.spawn(defmt::unwrap!(follow_cable(cables)));
        tasks.spawn(defmt::unwrap!(follow_log(lines)));
    }
    tasks.spawn(defmt::unwrap!(walk()));
}

/// How often each of two saw a cable come or go, and how many lines each of two read.
static CABLES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static LINES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

fn both(of: &[AtomicU32; 2], count: u32) -> bool {
    of.iter().all(|one| one.load(Relaxed) == count)
}

#[embassy_executor::task(pool_size = 2)]
async fn follow_cable(count: &'static AtomicU32) {
    for is_there in [true, false].into_iter().cycle() {
        power::cable(is_there).await;
        count.fetch_add(1, Relaxed);
    }
}

#[embassy_executor::task(pool_size = 2)]
async fn follow_log(count: &'static AtomicU32) {
    let log: &dyn port::Log = &ports::log::Kept;
    let (mut reader, mut room) = (log.reader(), [0; LONGEST]);
    loop {
        log.more(&reader).await;
        while let Some(read) = log.read(&mut reader, &mut room) {
            if matches!(read, Read::Line(line) if line.tag == "test") {
                count.fetch_add(1, Relaxed);
            }
        }
    }
}

/// Not in the task, which would need the room for it on the stack each time that it runs.
#[inline(never)]
fn device() -> Device {
    // SAFETY: nothing else has it, this runs once, and any bits are a report.
    let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
    *report = Report { mark: MARK, length: 0, said: [0; 2048] };
    let mut settings = Settings::default();
    settings.lock.after = LockAfter::Never;
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<System<Rooms>>> = MaybeUninit::uninit()));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let guests = Guests { low: &LOW, empty: &EMPTY, alarm: &ALARM };
    Device {
        shell: Shell::new_in(place, || System::new(Rooms(Shelves::start(arena, &made::MANIFEST))), settings),
        notices: Notices::new(guests),
        on: "",
        pen: Pen(report),
    }
}

fn set_clock(hour: u8, minute: u8, second: u8) {
    calendar::set(Stamp { year: 2026, month: 12, day: 26, hour, minute, second });
}

#[embassy_executor::task]
async fn walk() {
    let mut device = device();
    let battery: &dyn port::Battery = &ports::battery::Kept;

    set_clock(6, 59, 0);
    let first = condition::now(&Clock::default());
    let has_time = first.time.as_str() == "06:59"
        && first.clock == 1_798_268_340
        && first.date.is_some_and(|date| (date.weekday, date.day, date.month) == (6, 26, 12));
    device.pen.check("the time is there before the battery", has_time && first.battery.is_none());
    device.wait("the battery comes", 30, |_| battery.charge().percent.is_some()).await;
    try_clock(&mut device.pen).await;

    let log: &dyn port::Log = &ports::log::Kept;
    for number in 0..5 {
        log.say(Level::Info, "test", format_args!("line {number}"));
    }
    device.wait("two read the same five lines", 2, |_| both(&LINES, 5)).await;

    // The emulator starts with a cable in.
    device.wait("two know of the cable that is there", 10, |_| both(&CABLES, 1)).await;
    device.pen.check("the condition has it", condition::now(&Clock::default()).has_cable);
    device.pen.say(format_args!("do charger usb false"));
    device.wait("two hear that it left", 10, |_| both(&CABLES, 2)).await;
    device.pen.check(
        "the condition knows that too",
        !condition::now(&Clock::default()).has_cable && !battery.charge().is_charging,
    );
    device.pen.say(format_args!("do gauge soc 9"));
    device.wait("little is left", 10, |device| device.on == LOW.0).await;
    device.pen.check("it says how much", DRAWN.lock(|drawn| drawn.1.as_str() == "9"));
    let is_the_same = [battery.charge(); 2].iter().all(|charge| charge.percent == Some(9));
    device.pen.check("any number can ask for it", is_the_same && condition::now(&Clock::default()).battery == Some(9));
    device.press(Key::Ok).await;
    device.wait("a key ends that", 2, |device| device.on.is_empty()).await;

    device.pen.say(format_args!("do charger usb true"));
    device.wait("two hear that it came", 10, |_| both(&CABLES, 3)).await;
    device.wait("it charges", 10, |_| battery.charge().is_charging && condition::now(&Clock::default()).charging).await;
    device.pen.say(format_args!("do charger usb false"));
    device.wait("two hear that it left once more", 10, |_| both(&CABLES, 4)).await;
    device.wait("little is left once more", 10, |device| device.on == LOW.0).await;
    device.pen.say(format_args!("do charger usb true"));
    device.wait("the cable takes that back", 10, |device| device.on.is_empty()).await;
    device.pen.say(format_args!("do gauge soc 80"));
    device.wait("it has more", 10, |_| battery.charge().percent == Some(80)).await;
    device.pen.say(format_args!("do charger usb false"));
    device.wait("two hear that it left again", 10, |_| both(&CABLES, 6)).await;

    device.pen.say(format_args!("do gauge voltage-mv 3100"));
    device.wait("the battery is empty", 10, |device| device.on == EMPTY.0).await;
    device.press(Key::Back).await;
    device.wait("not now", 2, |device| device.on.is_empty() && power::known().empty == Notice::None).await;
    device.pen.say(format_args!("do gauge voltage-mv 3900"));

    alarm(7, 0);
    set_clock(6, 59, 55);
    device.wait("the alarm rings", 15, |device| device.on == ALARM.0).await;
    device.pen.check("it says for when", DRAWN.lock(|drawn| drawn.1.as_str() == "007:00"));
    device.press(Key::Back).await;
    device.wait("a little later", 2, |device| device.on.is_empty() && calendar::ringing().is_none()).await;
    alarm(7, 30);
    set_clock(7, 29, 55);
    device.wait("the next one rings", 15, |device| device.on == ALARM.0).await;
    device.press(Key::Ok).await;
    device.wait("it stops", 2, |device| device.on.is_empty() && calendar::ringing().is_none()).await;
    let is_off = calendar::alarms()[0].is_some_and(|alarm| !alarm.is_on);
    device.pen.check("one for a single time is off then", is_off);

    device.pen.say(format_args!("end"));
    loop {
        device.turn().await;
    }
}

fn alarm(hour: u8, minute: u8) {
    let mut list = [None; COUNT];
    list[0] = Some(Alarm { hour, minute, days: Days::NONE, is_on: true });
    calendar::set_alarms(list);
}

/// Several waits in one task, one of them never over, and none that ends too early.
async fn try_clock(pen: &mut Pen) {
    let clock: &dyn port::Clock = &ports::clock::Ticking;
    let mut early = 0;
    for round in 0..200 {
        let start = clock.now();
        let until = async |after: u64| {
            clock.until(start + after).await;
            u32::from(clock.now() < start + after)
        };
        let given_up = clock.within(4, || clock.until(u64::MAX));
        let (one, two, none) = join3(until(1 + round % 7), until(9), given_up).await;
        early += one + two + u32::from(none.is_some());
    }
    pen.check("no wait ends early", early == 0);
    let date = clock.date();
    pen.check("the date is the same", (date.year, date.month, date.day) == (2026, 12, 26));
}
