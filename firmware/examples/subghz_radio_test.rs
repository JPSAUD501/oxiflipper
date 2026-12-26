// SPDX-License-Identifier: GPL-3.0-only

//! Puts the CC1101 of the emulator behind our driver of the chip: a short walk through all that its model can do, for who
//! writes a driver or a screen on top. scripts/radios-test/subghz.py runs it, plays the other side, and says what is not
//! right. It is only a program for the emulator. The driver of the firmware has the wiring below in a place of its own.
//!
//! It sends when OK is pressed, and never by itself.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{convert::Infallible, marker::PhantomData};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{
    gpio::Output,
    interrupt,
    interrupt::InterruptExt,
    mode::Blocking,
    pac,
    spi::{self, Spi, mode::Master},
    time::Hertz,
};
use embassy_time::{Delay, Timer};
use embedded_hal::digital::{ErrorType, InputPin};
use oxiflipper_cc1101::{
    DataPin, Frequency, Front, Identity, LONGEST_PACKET, Payload, Place, Preset, Pull, Radio, Range, Rules,
    Trouble, Wiring,
};
use oxiflipper_design::Key;
use oxiflipper_edges::Heard;
use oxiflipper_parts::keys::Contacts;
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
use report::Findings;
use shared::Shared;
use signals::{
    Dma,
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

/// The chip inside, on the parts of a bench that somebody has.
struct Inside<'b>(PhantomData<&'b ()>);

impl<'b> oxiflipper_cc1101::Board for Inside<'b> {
    type Bus = Spi<'b, Blocking, Master>;
    type Output = &'b mut Output<'static>;
    type Input = Ready;
    type Delay = Delay;
}

/// MISO, which the bus has as its own. The chip says there that it is awake.
struct Ready;

impl ErrorType for Ready {
    type Error = Infallible;
}

impl InputPin for Ready {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(pac::GPIOB.idr().read().idr(4) == pac::gpio::vals::Idr::High)
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
    }
}

/// The data pin, only to look at.
struct Data<'b>(embassy_stm32::gpio::Flex<'b>);

impl DataPin for Data<'_> {
    fn is_high(&mut self, pull: Pull) -> bool {
        self.0.set_as_input(match pull {
            Pull::Up => embassy_stm32::gpio::Pull::Up,
            Pull::Down => embassy_stm32::gpio::Pull::Down,
        });
        self.0.is_high()
    }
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
    let mut config = spi::Config::default();
    config.mode = spi::MODE_0;
    config.frequency = Hertz::mhz(4);
    let bus = Spi::new_blocking(
        bench.spi.reborrow(),
        bench.spi_clock.reborrow(),
        bench.spi_out.reborrow(),
        bench.spi_in.reborrow(),
        config,
    );
    let wiring = Wiring { bus, select: &mut bench.subghz_select, ready: Ready, delay: Delay };
    let mut radio = Radio::<Inside>::new(wiring, Front::Inside { switch: &mut bench.subghz_antenna });
    let frequency = defmt::unwrap!(Frequency::new(433_920_000));
    let rules = Rules { range: Range::Usual, place: Place::Ignored };
    macro_rules! data {
        () => {
            (
                bench.timer_2.reborrow(),
                Dma { first: bench.dma2_channel_1.reborrow(), second: bench.dma2_channel_2.reborrow() },
                bench.subghz_data.reborrow(),
            )
        };
    }

    let mut data = Data(embassy_stm32::gpio::Flex::new(bench.subghz_data.reborrow()));
    let identity = radio.check(&mut data).await?;
    drop(data);
    findings.is("it is there, and its data pin follows it", identity == Identity { part: 0, version: 20 });

    // Edges in: the script waits until the chip listens, and then plays them.
    let mut tuned = radio.tune(&Preset::AM650, frequency).await?;
    let mut receiving = tuned.receive().await?;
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
    drop(receiving);

    // A packet in.
    drop(tuned);
    let mut tuned = radio.tune(&Preset::GFSK, frequency).await?;
    let mut buffer = [0; LONGEST_PACKET];
    let received = tuned.receive().await?.next(&mut buffer).await?;
    findings.is("the packet", &buffer[..received.length] == PACKET);
    findings.check("its strength under 0 dBm", received.strength.dbm().unsigned_abs().into(), 62);
    findings.check("its quality", received.quality.into(), 33);

    // A packet out.
    ok(keys).await;
    tuned.send(&rules, defmt::unwrap!(Payload::new(ANSWER))).await?;
    findings.is("a packet is sent", true);
    drop(tuned);

    // Edges out.
    let mut tuned = radio.tune(&Preset::AM650, frequency).await?;
    ok(keys).await;
    let (timer, dma, pin) = data!();
    let standby = Standby::new(timer, dma, pin);
    let mut sender = standby.start(tuned.send(&rules).await?);
    let mut pulses = SENT.into_iter().map(|length| {
        let level = if length > 0 { Level::High } else { Level::Low };
        Pulse::new(level, length.unsigned_abs())
    });
    let sent = sender.send(&mut pulses).await;
    findings.is("pulses are sent", sent.is_ok());
    drop(sender);
    drop(tuned);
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
