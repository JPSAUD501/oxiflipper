// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top of the device, for whoever is told which one only while it runs: a script, an agent, the GPIO app. A
//! driver that knows its pins borrows them from their turn by their fields, and the compiler sees who shares what. Here a
//! [`Header`] gives them out one by one, and says no to a second one that asks.
//!
//! All that it gives lets go of its pins when it is dropped, whatever it was in the middle of. A pin that nobody has is
//! analog, which is how upstream leaves it: nothing holds it, and it takes no current.

#![allow(dead_code, reason = "the app, the scripts and the agents that use it are not written yet")]

use core::{
    cell::Cell,
    marker::PhantomData,
    ops::{Deref, DerefMut},
};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    gpio::{Flex, Level, Pull, Speed},
    pac,
    peripherals::*,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_header::Pin;

use crate::{
    bench::Bench,
    shared::{HeaderPins, LowPowerSerial, Probe, Serial},
};

pub mod clock_out;
pub mod converter;
pub mod edges;
pub mod five_volts;
pub mod modules;
pub mod one_wire;
pub mod pulses;
pub mod serial;
pub mod wires;

/// Why there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, defmt::Format)]
pub enum Refusal {
    /// Somebody else has the pin, or a part that it takes.
    InUse,
    /// The pin cannot do that.
    Unable,
    /// The part did not start.
    Broken,
}

/// What of the header this job has, and what of that is given out.
pub struct Header<'b> {
    free: Cell<u32>,
    _parts: PhantomData<&'b mut ()>,
}

/// One bit for each part. The first ones are the pins, in the order of [`Pin::ALL`].
#[derive(Clone, Copy)]
struct Parts(u32);

impl Parts {
    const CONVERTER: Self = Self(1 << 16);
    const TIMER_1: Self = Self(1 << 17);
    const LOW_POWER_TIMER_2: Self = Self(1 << 18);
    const SPI: Self = Self(1 << 19);
    const I2C: Self = Self(1 << 20);
    const USART: Self = Self(1 << 21);
    const LPUART: Self = Self(1 << 22);
    /// The queue of [`edges::Watch`].
    const CHANGES: Self = Self(1 << 23);

    /// The first of the lines that tell of an edge: 0, 1, 2, 4, 7 and 14.
    const LINES: u32 = 24;

    const fn pin(pin: Pin) -> Self {
        Self(1 << pin as u8)
    }

    const fn line(place: usize) -> Self {
        Self(1 << (Self::LINES + place as u32))
    }

    const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn pins<const COUNT: usize>(pins: [Pin; COUNT]) -> Self {
        let mut all = Self(0);
        let mut place = 0;
        while place < COUNT {
            all = all.and(Self::pin(pins[place]));
            place += 1;
        }
        all
    }
}

/// These are this one's until it is dropped.
struct Claim<'h> {
    free: &'h Cell<u32>,
    parts: Parts,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.free.set(self.free.get() | self.parts.0);
    }
}

impl<'b> Header<'b> {
    /// From the turns that the job has. What the others have is in use for it, so with the pins and without the bench it can
    /// drive B2, and not wait for its edges.
    pub fn new(
        bench: Option<&'b mut Bench>,
        pins: Option<&'b mut HeaderPins>,
        serial: Option<&'b mut Serial>,
        low_power: Option<&'b mut LowPowerSerial>,
        probe: Option<&'b mut Probe>,
    ) -> Self {
        let bench = bench.map_or(Parts(0), |_| {
            Parts::pin(Pin::OneWire)
                .and(Parts::TIMER_1)
                .and(Parts::SPI)
                .and(edges::line(2))
                .and(edges::line(14))
        });
        let pins = pins.map_or(Parts(0), |_| {
            Parts::pins([Pin::A7, Pin::A6, Pin::A4, Pin::B3, Pin::B2, Pin::C3])
                .and(Parts::CONVERTER)
                .and(Parts::LOW_POWER_TIMER_2)
                .and(Parts::CHANGES)
                .and(edges::line(4))
        });
        let serial = serial.map_or(Parts(0), |_| Parts::pins([Pin::Tx, Pin::Rx]).and(Parts::USART).and(edges::line(7)));
        let low_power = low_power.map_or(Parts(0), |_| {
            Parts::pins([Pin::C1, Pin::C0]).and(Parts::LPUART).and(Parts::I2C).and(edges::line(0)).and(edges::line(1))
        });
        let probe = probe.map_or(Parts(0), |_| Parts::pins([Pin::Swc, Pin::Sio]));
        let free = bench.and(pins).and(serial).and(low_power).and(probe);
        Self { free: Cell::new(free.0), _parts: PhantomData }
    }

    fn claim(&self, parts: Parts) -> Result<Claim<'_>, Refusal> {
        let free = self.free.get();
        if free & parts.0 != parts.0 {
            return Err(Refusal::InUse);
        }
        self.free.set(free & !parts.0);
        Ok(Claim { free: &self.free, parts })
    }

    /// Whether nobody has it now.
    pub fn is_free(&self, pin: Pin) -> bool {
        self.free.get() & Parts::pin(pin).0 != 0
    }

    pub fn pin(&self, pin: Pin) -> Result<Loose<'_>, Refusal> {
        let claim = self.claim(Parts::pin(pin))?;
        Ok(Loose { wire: wire(pin), pin, _claim: claim })
    }
}

/// How long a part of the chip may take to start. Upstream gives them 500 ms.
const PATIENCE: Duration = Duration::from_millis(500);

/// Waits for a part of the chip.
async fn until(is_so: impl Fn() -> bool) -> Result<(), Refusal> {
    // Most take a few microseconds.
    let start = DWT::cycle_count();
    while DWT::cycle_count().wrapping_sub(start) < 64 * 20 {
        if is_so() {
            return Ok(());
        }
    }
    let end = Instant::now() + PATIENCE;
    while !is_so() {
        if Instant::now() > end {
            return Err(Refusal::Broken);
        }
        Timer::after_millis(1).await;
    }
    Ok(())
}

/// The number of a pin as Embassy counts them, 16 for each port.
const fn place(pin: Pin) -> u8 {
    const A: u8 = 0;
    const B: u8 = 16;
    const C: u8 = 32;
    match pin {
        Pin::A7 => A + 7,
        Pin::A6 => A + 6,
        Pin::A4 => A + 4,
        Pin::B3 => B + 3,
        Pin::B2 => B + 2,
        Pin::C3 => C + 3,
        Pin::Swc => A + 14,
        Pin::Sio => A + 13,
        Pin::Tx => B + 6,
        Pin::Rx => B + 7,
        Pin::C1 => C + 1,
        Pin::C0 => C,
        Pin::OneWire => B + 14,
    }
}

/// Right now, from an interrupt too. The pin already drives.
fn set(pin: Pin, level: Level) {
    let place = place(pin);
    let port = [pac::GPIOA, pac::GPIOB, pac::GPIOC][usize::from(place / 16)];
    let half = if level == Level::High { 0 } else { 16 };
    port.bsrr().write_value(pac::gpio::regs::Bsrr(1 << (place % 16 + half)));
}

/// A pin that is analog again, and without a pull, once this is dropped. Embassy leaves the pull, and upstream does not.
struct Wire(Flex<'static>);

impl Deref for Wire {
    type Target = Flex<'static>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Wire {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.0.set_as_input(Pull::None);
    }
}

fn wire(pin: Pin) -> Wire {
    // SAFETY: whoever calls this has the claim to the pin, which is there once, and the header borrows the pin itself from
    // its turn for as long as it gives claims.
    let flex = unsafe {
        match pin {
            Pin::A7 => Flex::new(PA7::steal()),
            Pin::A6 => Flex::new(PA6::steal()),
            Pin::A4 => Flex::new(PA4::steal()),
            Pin::B3 => Flex::new(PB3::steal()),
            Pin::B2 => Flex::new(PB2::steal()),
            Pin::C3 => Flex::new(PC3::steal()),
            Pin::Swc => Flex::new(PA14::steal()),
            Pin::Sio => Flex::new(PA13::steal()),
            Pin::Tx => Flex::new(PB6::steal()),
            Pin::Rx => Flex::new(PB7::steal()),
            Pin::C1 => Flex::new(PC1::steal()),
            Pin::C0 => Flex::new(PC0::steal()),
            Pin::OneWire => Flex::new(PB14::steal()),
        }
    };
    Wire(flex)
}

/// A pin that does what one tells it.
pub struct Loose<'h> {
    wire: Wire,
    pin: Pin,
    _claim: Claim<'h>,
}

impl Loose<'_> {
    pub const fn pin(&self) -> Pin {
        self.pin
    }

    pub fn hear(&mut self, pull: Pull) {
        self.wire.set_as_input(pull);
    }

    /// Holds it at this, high and low. The level is there first, so that no other one goes out before it.
    pub fn drive(&mut self, level: Level) {
        self.wire.set_level(level);
        self.wire.set_as_output(Speed::VeryHigh);
    }

    /// Holds it low, or lets go of it. Then a pull or somebody outside says what it is.
    pub fn drive_open(&mut self, level: Level, pull: Pull) {
        self.wire.set_level(level);
        self.wire.set_as_input_output_pull(Speed::VeryHigh, pull);
    }

    pub fn let_go(&mut self) {
        self.wire.set_as_input(Pull::None);
        self.wire.set_as_analog();
    }

    /// For one that already drives.
    pub fn set(&mut self, level: Level) {
        self.wire.set_level(level);
    }

    /// What is on it, also while it drives. One that is not what it was told to be is held by somebody stronger. An analog
    /// one reads low.
    pub fn level(&self) -> Level {
        self.wire.level()
    }
}
