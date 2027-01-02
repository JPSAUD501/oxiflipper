// SPDX-License-Identifier: GPL-3.0-only

//! Makes every mistake that a firmware can, one after the other, and writes down what the start after each one says about
//! it. Then it rests with an alarm every few minutes, for as long as somebody lets it. It is the firmware without its
//! screens. `cargo modules --example services_test` builds it, and scripts/services-test/run.py runs it in the emulator and
//! says if it held.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need, and the ones that only this needs.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    hint::black_box,
    mem::MaybeUninit,
    pin::pin,
    ptr::{addr_of_mut, read_volatile},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job as AppJob, Needs, Runner};
use oxiflipper_area_badusb::{Badusb, Found, Held, Work};
use oxiflipper_firmware_modules::{BadusbPorts, Errand, Marked};
use oxiflipper_modules::{Beside, Ground, Source, read};
use oxiflipper_ports::{Files, Stop};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_rescue::Mode;
use oxiflipper_services::{
    Text,
    alarm::{Alarm, COUNT, Days},
    calendar::{Stamp, at, seconds},
};
use oxiflipper_ui::{Cases as _, sort};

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
#[path = "trial/line.rs"]
mod line;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "module_test/outside.rs"]
mod outside;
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

use arena::Arena;
use board::Board;
use line::Straight;
use loader::Loaded;
use outside::{Always, Computer, NoCard, Time};
use shared::Shared;

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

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
        if let Some(record) = record {
            record.tell(&mut |line| {
                self.say(" | ");
                self.say(line);
            });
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
        3 => tasks.spawn(defmt::unwrap!(ask_too_much_of_a_part())),
        4 => _ = dig(&[start; 64]),
        5 => tasks.spawn(defmt::unwrap!(hang())),
        // SAFETY: it is not. That is what this is for.
        6 => _ = unsafe { read_volatile(black_box(0x10) as *const u32) },
        7 => {
            // SAFETY: nobody handles it, which is what this is for.
            unsafe { interrupt::CRS.enable() };
            interrupt::CRS.pend();
        }
        // Beside it are the short calls.
        8 => asm::udf(),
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

/// Goes on with a work that is over, which the work itself notices. Its code is that of a part from the card.
#[embassy_executor::task]
async fn ask_too_much_of_a_part() {
    let arena: &'static Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let part = defmt::unwrap!(made::MANIFEST.find("badusb"), "`cargo modules` did not build this");
    let mut block = defmt::unwrap!(arena.block_for(part));
    let (bytes, base) = <&Arena as Ground>::bytes(&mut block);
    defmt::unwrap!(read(&made::MANIFEST, part, &mut InFlash(BADUSB), bytes, base).ok());
    let code: Loaded = arena.begin(part, "badusb", block);

    let jobs = Runner::<_, Found, 1>::new();
    let work = Work::Shuffle;
    defmt::unwrap!(jobs.start(AppJob { number: 1, effect: Effect::Reads, needs: Needs::NOTHING, work: () }).ok());
    let (running, ()) = jobs.next().await;
    let (computer, mut held, stop) = (Computer::default(), Held::default(), Stop::new());
    let ports = BadusbPorts { files: Files::new(&NoCard), keyboard: &mut &computer, clock: &Time, random: &Always(7) };
    let (line, stop) = (Straight::<Badusb>(running.tell()), &stop);
    let (work, held) = (Marked::see::<Badusb, sort::Work>(&work), Marked::lend::<Badusb, sort::Held>(&mut held));
    let errand = Errand { work, held, permit: None, stop, line: &line };
    let place = defmt::unwrap!(code.room().and_then(|room| arena.block(room)));
    let mut doing = pin!(defmt::unwrap!(code.begin::<Badusb>(place, errand, ports)));
    doing.as_mut().await;
    doing.await;
}

/// The one part that this opens, or nothing when `cargo modules` did not build this.
const BADUSB: &[u8] = {
    let mut at = 0;
    loop {
        if at == made::FILES.len() {
            break &[];
        }
        if let b"badusb" = made::FILES[at].0.as_bytes() {
            break made::FILES[at].1;
        }
        at += 1;
    }
};

struct InFlash(&'static [u8]);

impl Source for InFlash {
    type Error = ();

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, ()> {
        while beside() {}
        let (now, later) = self.0.split_at(into.len().min(self.0.len()));
        into[..now.len()].copy_from_slice(now);
        self.0 = later;
        Ok(now.len())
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
