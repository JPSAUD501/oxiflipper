// SPDX-License-Identifier: GPL-3.0-only

//! Puts the Sub-GHz chip inside through its states, over the wires of the bench. scripts/subghz-test/run.py runs it in
//! the emulator, and looks from outside at what the chip does.
//!
//! It checks the chip by itself and then waits: Right makes it listen, and only OK makes it send.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::sync::atomic::AtomicU32;

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::select;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::Timer;
use oxiflipper_cc1101::{Airtime, Failed, Frequency, Place, Preset, Range, Refusal, Rules, Trouble};
use oxiflipper_design::Key;
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_services::log::{LONGEST, Level as LogLevel, Read};
use oxiflipper_signal::{Level, Pulse};
use panic_probe as _;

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
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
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
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use bench::Bench;
use board::Board;
use keys::Keys;
use radios::subghz::{Data, Inside, Wires, airtime, inside, region, tell};
use report::Findings;
use shared::Shared;
use signals::{Dma, Rings, subghz::Standby};
use turns::Turns;

/// The remote that run.py puts on the air, and a file that lets the device send there for 1 percent of an hour.
const REMOTE: u32 = 433_940_000;
const FILE: [u8; 22] = [
    0x0A, 0x02, b'B', b'R', 0x12, 0x10, 0x08, 0x90, 0xA3, 0xBF, 0xCE, 0x01, 0x10, 0xF0, 0xBC, 0xA9, 0xCF, 0x01, 0x18,
    0x0A, 0x20, 0x01,
];
const SHARE: u64 = 36;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(try_all(&shared.bench, board.identity.region, board.keys)));
    loop {
        asm::wfi();
    }
}

fn at(hertz: u32) -> Frequency {
    defmt::unwrap!(Frequency::new(hertz))
}

/// By the fields of the bench, because the pin of the signal goes to somebody else.
macro_rules! radio {
    ($bench:expr) => {
        inside(
            Wires {
                spi: $bench.spi.reborrow(),
                clock: $bench.spi_clock.reborrow(),
                input: $bench.spi_in.reborrow(),
                output: $bench.spi_out.reborrow(),
            },
            &mut $bench.subghz_select,
            &mut $bench.subghz_antenna,
        )
    };
}

#[embassy_executor::task]
async fn try_all(bench: &'static Turns<Bench>, factory: Option<identity::Region>, wires: keys::Wires) {
    let mut found = Findings;
    let memory: Option<&'static mut _> =
        cortex_m::singleton!(: [[AtomicU32; 512]; 2] = [const { [const { AtomicU32::new(0) }; 512] }; 2]);
    let rings = &mut Rings::new(defmt::unwrap!(memory));
    let mut keys = Keys::new(wires);
    let airtime = airtime();
    let region = region(factory, Some(&FILE));
    let rules = Rules { range: Range::Usual, place: Place::of(region.as_ref()) };
    found.is("the file of the phone gives the country", region.is_some_and(|region| region.country == *b"BR"));

    {
        let mut turn = bench.take().await;
        let bench = &mut *turn;
        let mut radio = radio!(bench);
        let checked = radio.check(&mut Data::new(bench.subghz_data.reborrow()));
        found.check("the chip and its data pin answer, version", checked.map_or(0, |chip| chip.version.into()), 20);
    }

    log::take_up_to(LogLevel::Debug as u8);
    tell("inside", &Preset::AM650);
    found.is("the log has the settings of the chip", is_told(" 08=32") && is_told("power [00, C0"));

    found.is("it waits for Right", true);
    press(&mut keys, Key::Right).await;
    let loud = scan(&mut *bench.take().await).await;
    found.check("of 31 hops around a remote, so many hear it", loud.unwrap_or(0), 31);
    // The job is dropped while the chip listens.
    let mut turn = bench.take().await;
    select(listen(&mut turn), Timer::after_millis(5)).await;
    drop(turn);

    found.is("it waits for OK", true);
    press(&mut keys, Key::Ok).await;
    let mut turn = bench.take().await;
    let refused = send(&mut turn, rings, 315_000_000, &rules, &airtime, 0).await;
    found.is("it does not send outside the bands", refused == Err(Trouble::Refused(Refusal::OutsideBands)));
    found.is("it sends inside", send(&mut turn, rings, REMOTE, &rules, &airtime, 0).await.is_ok());
    drop(turn);
    let mut turn = bench.take().await;
    let ended = send(&mut turn, rings, REMOTE, &rules, &airtime, SHARE).await;
    found.is("the time ends in the middle of a signal", is_time_up(ended));
    drop(turn);
    let mut turn = bench.take().await;
    found.is("and the next job is refused", is_time_up(send(&mut turn, rings, REMOTE, &rules, &airtime, 0).await));
    drop(turn);
    found.end();
}

const fn is_time_up(sent: Result<(), Trouble>) -> bool {
    matches!(sent, Err(Trouble::Refused(Refusal::TimeUp { minutes: 60..=65 })))
}

fn is_told(what: &str) -> bool {
    let (mut lines, mut room) = (log::reader(), [0; LONGEST]);
    while let Some(line) = log::read(&mut lines, &mut room) {
        if matches!(line, Read::Line(line) if line.text.contains(what)) {
            return true;
        }
    }
    false
}

async fn press(keys: &mut Keys, wanted: Key) {
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if contacts.read(keys.closed()) == Some((wanted, true)) {
            return;
        }
    }
}

/// The second look of the frequency analyzer. How many of its hops hear the remote.
async fn scan(bench: &mut Bench) -> Result<u32, Trouble> {
    const ENOUGH: i16 = -60;
    let trouble = |failed: Failed<Inside<'_>>| failed.trouble;
    let first = REMOTE - 300_000;
    let tuned = radio!(bench).tune(&Preset::SCAN_NARROW, at(first)).map_err(trouble)?;
    let mut receiving = tuned.isolate().receive().map_err(trouble)?;
    let mut loud = 0;
    for hop in 0..31 {
        let tuned = receiving.stop().map_err(trouble)?.retune(at(first + hop * 20_000)).map_err(trouble)?;
        receiving = tuned.receive().map_err(trouble)?;
        Timer::after_millis(2).await;
        loud += u32::from(receiving.strength()?.dbm() > ENOUGH);
    }
    // Far from it nothing is heard.
    let elsewhere = receiving.off().tune(&Preset::AM650, at(868_350_000)).map_err(trouble)?;
    let strength = elsewhere.receive().map_err(trouble)?.strength()?;
    Ok(if strength.dbm() > ENOUGH { 0 } else { loud })
}

async fn listen(bench: &mut Bench) {
    let _receiving = radio!(bench).tune(&Preset::AM650, at(REMOTE)).and_then(|tuned| tuned.receive());
    core::future::pending().await
}

/// Ten pulses, and then a silence of so many seconds that belongs to the signal.
async fn send(
    bench: &mut Bench,
    rings: &mut Rings<'static>,
    hertz: u32,
    rules: &Rules<'_>,
    airtime: &Airtime,
    silence: u64,
) -> Result<(), Trouble> {
    let standby = Standby::new(
        bench.timer_2.reborrow(),
        Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        },
        bench.subghz_data.reborrow(),
    );
    let sending = radio!(bench).tune(&Preset::AM650, at(hertz)).and_then(|tuned| tuned.send(rules, airtime));
    let mut sender = standby.start(sending.map_err(|failed| failed.trouble)?);
    let mut pulses = (1..=10).map(|step| Pulse::new(if step % 2 == 1 { Level::High } else { Level::Low }, step * 100));
    sender.send(&mut pulses).await.map_err(|_| Trouble::DataPin)?;
    Timer::after_secs(silence).await;
    sender.on_air().confirm()
}
