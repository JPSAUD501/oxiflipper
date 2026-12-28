// SPDX-License-Identifier: GPL-3.0-only

//! Makes every mistake that a firmware can, one after the other, and writes down what the start after each one says about
//! it. Then it rests with an alarm every few minutes, for as long as somebody lets it. It is the firmware without its
//! screens. scripts/services-test/run.py runs it in the emulator, and says if it held.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need, and the ones that only this needs.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    hint::black_box,
    mem::MaybeUninit,
    ptr::{addr_of_mut, read_volatile},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Instant, Timer};
use oxiflipper_rescue::Mode;
use oxiflipper_services::{
    Text,
    alarm::{Alarm, COUNT, Days},
    calendar::{Stamp, at, seconds},
};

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
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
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

use board::Board;
use shared::Shared;

/// What run.py finds in the memory, by its mark. It outlives each restart. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// How many starts there were.
    starts: u32,
    /// Seconds since the last start, by the clock of the tasks and by the date.
    seconds: u32,
    by_date: u32,
    /// How often the chip slept deeply.
    stops: u32,
    /// The alarms that rang, the most that one was late, in seconds, and the ones that rang too early or not at all.
    alarms: u32,
    latest: u32,
    wrong: u32,
    length: u32,
    /// What each start said, a line each.
    said: [u8; 3072],
}

const MARK: [u8; 16] = *b"oxi services 1\0\0";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

impl Report {
    fn say(&mut self, text: &str) {
        let room = &mut self.said[self.length as usize..];
        let length = text.len().min(room.len());
        room[..length].copy_from_slice(&text.as_bytes()[..length]);
        self.length += length as u32;
    }

    /// Not in the frame of `main`, where what the record has of the stack would get into the next one.
    #[inline(never)]
    fn tell(&mut self, start: u32) {
        let Some(last) = crash::last() else { return };
        let record = crash::waiting().map(|(record, _)| record);
        crash::is_written();
        // The year says whether the date went on through the restart.
        self.say(Text::<32>::from_format(format_args!("{start} {last:?} {}", calendar::now().year)).as_str());
        for part in record.iter().flat_map(|record| record.lines()) {
            self.say(" | ");
            self.say(part.as_str());
        }
        self.say("\n");
    }
}

/// What [`Report`] says about them.
struct Alarms {
    count: AtomicU32,
    latest: AtomicU32,
    wrong: AtomicU32,
}

static ALARMS: Alarms = Alarms { count: AtomicU32::new(0), latest: AtomicU32::new(0), wrong: AtomicU32::new(0) };

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut board = Board::take();
    crash::protect(&mut board.memory_protection);
    crash::look_back();
    calendar::start(board.services.clock, board.services.saved);
    // SAFETY: nothing else has it, `main` runs once, and any bits are a report.
    let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
    if report.mark != MARK {
        *report = Report {
            mark: MARK,
            starts: 0,
            seconds: 0,
            by_date: 0,
            stops: 0,
            alarms: 0,
            latest: 0,
            wrong: 0,
            length: 0,
            said: [0; 3072],
        };
        // Close to where the most changes at once.
        calendar::set(Stamp { year: 2027, month: 12, day: 31, hour: 23, minute: 50, second: 0 });
    }
    let start = report.starts;
    report.starts += 1;
    report.tell(start);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    watch::start(board.services.watchdog);
    tasks.spawn(defmt::unwrap!(watch::run()));
    tasks.spawn(defmt::unwrap!(calendar::run()));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    match start {
        // run.py resets the chip then, as Left and Back do.
        0 => restart::at_once(Mode::Rom),
        1 => restart::at_once(Mode::Normal),
        2 => _ = [1, 2, 3][black_box(7)],
        3 => _ = dig(&[start; 64]),
        4 => tasks.spawn(defmt::unwrap!(hang())),
        // SAFETY: it is not. That is what this is for.
        5 => _ = unsafe { read_volatile(black_box(0x10) as *const u32) },
        6 => {
            // SAFETY: nobody handles it, which is what this is for.
            unsafe { interrupt::SAI1.enable() };
            interrupt::SAI1.pend();
        }
        _ => tasks.spawn(defmt::unwrap!(ring_and_rest())),
    }
    let mut core = board.services.core;
    let first = (Instant::now().as_secs(), seconds(calendar::now()));
    loop {
        sleep::rest(&mut core, || false);
        // The date is not a copy from before the sleep, and says as much time as the tasks have.
        report.seconds = (Instant::now().as_secs() - first.0) as u32;
        report.by_date = seconds(calendar::now()).unwrap_or(0).wrapping_sub(first.1.unwrap_or(0));
        report.stops = sleep::stops();
        report.alarms = ALARMS.count.load(Relaxed);
        report.latest = ALARMS.latest.load(Relaxed);
        report.wrong = ALARMS.wrong.load(Relaxed);
    }
}

/// Calls itself until there is no stack left.
#[inline(never)]
#[expect(unconditional_recursion, reason = "that is what this is for")]
fn dig(above: &[u32; 64]) -> u32 {
    let here = black_box(above.map(|word| word.wrapping_add(1)));
    dig(&here).wrapping_add(here[7])
}

#[embassy_executor::task]
async fn hang() {
    Timer::after_millis(1500).await;
    loop {
        asm::nop();
    }
}

/// An alarm two or three minutes from now, again and again. Each is stopped by a key.
#[embassy_executor::task]
async fn ring_and_rest() {
    let moment = || seconds(calendar::now()).unwrap_or(0);
    loop {
        let mut now = moment();
        let due = now - now % 60 + 180;
        let at = at(due);
        let mut list = [None; COUNT];
        list[0] = Some(Alarm { hour: at.hour, minute: at.minute, days: Days::NONE, is_on: true });
        calendar::set_alarms(list);
        while !calendar::bell().is_ringing() && now < due + 30 {
            Timer::after_secs(1).await;
            now = moment();
        }
        let has_rung = calendar::bell().is_ringing();
        ALARMS.count.fetch_add(has_rung.into(), Relaxed);
        ALARMS.latest.fetch_max(now.saturating_sub(due), Relaxed);
        ALARMS.wrong.fetch_add((!has_rung || now < due).into(), Relaxed);
        Timer::after_secs(3).await;
        calendar::stop();
    }
}
