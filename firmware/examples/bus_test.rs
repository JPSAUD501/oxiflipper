// SPDX-License-Identifier: GPL-3.0-only

//! Talks to the light, the charger and the gauge as the firmware does, and then goes wrong in each way that it can: nobody
//! at the address, a transfer that never ends, and one that nobody waits for any more. After each of them the next one has
//! to work. scripts/bus-test/run.py runs it in the emulator.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use cortex_m::{
    asm,
    peripheral::{DWT, NVIC},
};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
    pac::GPIOA,
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_parts::{charger, gauge, light as lamp};
use panic_probe as _;

#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/log.rs"]
mod log;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;

/// Nothing rings here.
mod feedback {
    pub fn ring() {}
    pub fn hush() {}
}

/// Only the trial writes to it.
mod light {
    use oxiflipper_design::Pattern;

    pub fn say(_: Option<Pattern>) {}
    pub fn alarm(_: Option<bool>) {}
    pub async fn blink(_: u64) {}
}

use bus::{Bus, Error, Speed, Step, Wires};
use report::Findings;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = defmt::unwrap!(cortex_m::Peripherals::take());
    core.DCB.enable_trace();
    core.DWT.enable_cycle_counter();
    let (p, _) = clock::start();
    for number in [interrupt::I2C1_EV, interrupt::I2C1_ER] {
        number.set_priority(Priority::P8);
    }
    time::start(p.LPTIM1, |_| {});
    // The slower one is right for every board.
    let bus = Bus::new(Wires { i2c: p.I2C1, clock: p.PA9, data: p.PA10 }, Speed::K100);
    let bus: &Bus = defmt::unwrap!(cortex_m::singleton!(: Bus = bus));
    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(look(bus)));
    loop {
        asm::wfi();
    }
}

/// Whether nobody hears of a transfer that ends.
fn ignore(is_ignored: bool) {
    for number in [interrupt::I2C1_EV, interrupt::I2C1_ER] {
        if is_ignored {
            NVIC::mask(number);
        } else {
            // SAFETY: it was on before, and its handler shares nothing outside of a critical section.
            unsafe { NVIC::unmask(number) };
        }
    }
}

async fn answers(bus: &Bus) -> bool {
    bus.read::<{ charger::State::LENGTH }>(charger::ADDRESS, charger::STATE).await.is_ok()
        && matches!(bus.read::<2>(gauge::ADDRESS, gauge::VOLTAGE).await, Ok(volts) if u16::from_le_bytes(volts) > 2500)
}

#[embassy_executor::task]
async fn look(bus: &'static Bus) {
    /// Nothing in the device has it.
    const NOBODY: u8 = 0x11;
    let mut findings = Findings;

    let _ = bus.write(lamp::ADDRESS, &lamp::RESET).await;
    findings.is(
        "a table is written in one turn",
        bus.run(lamp::ADDRESS, &[Step::Set(&lamp::START)], &mut []).await.is_ok(),
    );
    let mut are_there = true;
    for [register, value] in lamp::START {
        are_there &= bus.read(lamp::ADDRESS, register).await == Ok([value]);
    }
    findings.is("and every register of it is there", are_there);
    findings.is("the charger and the gauge answer", answers(bus).await);

    findings.is("nobody takes what is written", bus.write(NOBODY, &[0, 0]).await == Err(Error::NoAnswer));
    findings.is("nobody says what is asked", bus.read::<1>(NOBODY, 0).await == Err(Error::NoAnswer));
    let table = [[0, 0]; 3];
    findings.is("nobody takes a table", bus.run(NOBODY, &[Step::Set(&table)], &mut []).await == Err(Error::NoAnswer));
    findings.is("after that the others answer", answers(bus).await);
    findings.is("too much is refused", bus.write(lamp::ADDRESS, &[0; 34]).await == Err(Error::TooLong));

    ignore(true);
    let start = Instant::now();
    findings.is("one that never ends is given up", bus.read::<1>(charger::ADDRESS, 0).await == Err(Error::Stuck));
    let took = start.elapsed().as_millis();
    findings.is("after 50 ms", (50..60).contains(&took));
    ignore(false);
    findings.is("after that they answer", answers(bus).await);

    ignore(true);
    let dropped = with_timeout(Duration::from_millis(1), bus.read::<2>(gauge::ADDRESS, gauge::VOLTAGE)).await;
    ignore(false);
    findings.is("one is dropped halfway", dropped.is_err());
    findings.is("after that they answer", answers(bus).await);

    // With the interrupts and the turn, which in the emulator is all that takes time.
    let start = DWT::cycle_count();
    let is_read = answers(bus).await;
    findings.note("cycles of two answers", DWT::cycle_count().wrapping_sub(start));
    findings.is("and they were right", is_read);
    // The emulator says 0, which has no wire there. On a device it has to be 1.
    findings.note("the data wire is high", GPIOA.idr().read().idr(10).to_bits().into());
    Timer::after_millis(1).await;
    findings.end();
}
