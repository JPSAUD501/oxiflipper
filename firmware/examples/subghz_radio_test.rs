// SPDX-License-Identifier: GPL-3.0-only

//! Puts the CC1101 of the emulator behind our driver of the chip: a short walk through all that its model can do, for who
//! writes a driver or a screen on top. scripts/radios-test/subghz.py runs it, plays the other side, and says what is not
//! right. It is only a program for the emulator.
//!
//! It sends when OK is pressed, and never by itself.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::sync::atomic::AtomicU32;

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::Timer;
use oxiflipper_cc1101::{Failed, Frequency, Identity, LONGEST_PACKET, Payload, Place, Preset, Range, Rules, Trouble};
use oxiflipper_design::Key;
use oxiflipper_edges::Heard;
use oxiflipper_parts::keys::Contacts;
use oxiflipper_signal::{Level, Pulse};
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
#[path = "../src/placed.rs"]
mod placed;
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
use radios::subghz::{Data, Inside, Wires, airtime, inside};
use report::Findings;
use shared::Shared;
use signals::{
    Dma, Rings,
    subghz::{Air, Standby},
};
use turns::Turns;

/// What both sides say, and scripts/radios-test/subghz.py has the same.
const HEARD: [i32; 7] = [500, -1000, 1500, -500, 300, -700, 2000];
const SENT: [i32; 7] = [400, -800, 1200, -400, 400, -1600, 800];
const PACKET: &[u8] = b"from the other side";
const ANSWER: &[u8] = b"and back to it";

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
    tasks.spawn(defmt::unwrap!(walk(&shared.bench, board.keys)));
    loop {
        asm::wfi();
    }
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
async fn walk(bench: &'static Turns<Bench>, wires: keys::Wires) {
    let mut findings = Findings;
    let mut keys = Keys::new(wires);
    let done = try_all(&mut *bench.take().await, &mut findings, &mut keys).await;
    findings.is("the chip had no trouble", done.is_ok());
    findings.end();
}

async fn try_all(bench: &mut Bench, findings: &mut Findings, keys: &mut Keys) -> Result<(), Trouble> {
    let memory: Option<&'static mut _> =
        cortex_m::singleton!(: [[AtomicU32; 512]; 2] = [const { [const { AtomicU32::new(0) }; 512] }; 2]);
    let rings = &mut Rings::new(defmt::unwrap!(memory));
    let trouble = |failed: Failed<Inside<'_>>| failed.trouble;
    let frequency = defmt::unwrap!(Frequency::new(433_920_000));
    let (rules, airtime) = (Rules { range: Range::Usual, place: Place::Ignored }, airtime());
    macro_rules! data {
        () => {
            (
                bench.timer_2.reborrow(),
                Dma {
                    first: bench.dma2_channel_1.reborrow(),
                    second: bench.dma2_channel_2.reborrow(),
                    rings: rings.reborrow(),
                },
                bench.subghz_data.reborrow(),
            )
        };
    }

    let mut radio = radio!(bench);
    let identity = radio.check(&mut Data::new(bench.subghz_data.reborrow()))?;
    findings.is("it is there, and its data pin follows it", identity == Identity { part: 0, version: 20 });

    // Edges in: the script waits until the chip listens, and then plays them.
    let mut receiving = radio.tune(&Preset::AM650, frequency).and_then(|tuned| tuned.receive()).map_err(trouble)?;
    let (timer, dma, pin) = data!();
    let mut air = Air::new(timer, dma, pin);
    let mut right = 0;
    for wanted in HEARD {
        let pulse = loop {
            match air.hear().await {
                // Nobody knows how long the silence before the first one is.
                Heard::Pulse(pulse) if right > 0 || pulse.level() == Level::High => break Some(pulse),
                Heard::Lost => break None,
                Heard::Pulse(_) | Heard::Silence => {}
            }
        };
        let is_right = |pulse: Pulse| {
            (pulse.level() == Level::High) == (wanted > 0) && pulse.length().abs_diff(wanted.unsigned_abs()) <= 1
        };
        right += u32::from(pulse.is_some_and(is_right));
    }
    findings.check("pulses that came as they were given", right, HEARD.len() as u32);
    receiving.confirm()?;
    drop(air);

    // A packet in.
    let tuned = receiving.off().tune(&Preset::GFSK, frequency);
    let mut receiving = tuned.and_then(|tuned| tuned.receive()).map_err(trouble)?;
    let mut buffer = [0; LONGEST_PACKET];
    let received = receiving.next(&mut buffer).await?;
    findings.is("the packet", &buffer[..received.length] == PACKET);
    findings.check("its strength under 0 dBm", received.strength.dbm().unsigned_abs().into(), 62);
    findings.check("its quality", received.quality.into(), 33);

    // A packet out.
    let tuned = receiving.stop().map_err(trouble)?;
    ok(keys).await;
    let mut sending = tuned.send(&rules, &airtime, defmt::unwrap!(Payload::new(ANSWER))).map_err(trouble)?;
    sending.gone().await?;
    findings.is("a packet is sent", true);

    // Edges out.
    let tuned = sending.off().tune(&Preset::AM650, frequency).map_err(trouble)?;
    ok(keys).await;
    let (timer, dma, pin) = data!();
    let standby = Standby::new(timer, dma, pin);
    let mut sender = standby.start(tuned.send(&rules, &airtime).map_err(trouble)?);
    let mut pulses = SENT.into_iter().map(|length| {
        let level = if length > 0 { Level::High } else { Level::Low };
        Pulse::new(level, length.unsigned_abs())
    });
    let sent = sender.send(&mut pulses).await;
    findings.is("pulses are sent", sent.is_ok());
    drop(sender);
    Ok(())
}

/// Until it is pressed, and let go.
async fn ok(keys: &mut Keys) {
    let mut contacts = Contacts::default();
    loop {
        if contacts.is_at_rest() {
            keys.close().await;
        } else {
            Timer::after_millis(5).await;
        }
        if let Some((Key::Ok, false)) = contacts.read(keys.closed()) {
            return;
        }
    }
}
