// SPDX-License-Identifier: GPL-3.0-only

//! The pins on top of the device. [`owner`] says who has each of them. Whoever has a loan takes them out of its [`Header`]
//! one by one, by a name that is known only while it runs, and a second one that asks hears no.
//!
//! All that it gives lets go of its pins when it is dropped, whatever it was in the middle of. A pin that nobody has is
//! analog, which is how upstream leaves it: nothing holds it, and it takes no current.

#![allow(dead_code, reason = "the app, the scripts and the agents that use it are not written yet")]

use core::{
    marker::PhantomData,
    mem::ManuallyDrop,
    ops::{Deref, DerefMut},
};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    Peri,
    gpio::{self, AfType, Flex, Level, OutputType, Pull, Speed},
    pac,
    peripherals::*,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_header::{Parts, Pin};

use crate::speaker;

pub mod answer;
pub mod clock_out;
pub mod converter;
pub mod door;
pub mod edges;
pub mod five_volts;
pub mod heard;
pub mod modules;
pub mod one_wire;
pub mod owner;
pub mod pulses;
pub mod row;
pub mod samples;
pub mod scope;
pub mod serial;
pub mod spy;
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
    /// There is no memory for what it hears.
    NoRoom,
}

/// What of the header a job has. It comes out of its [`owner::Loan`], also with what the job [brings](owner::Loan::with).
#[derive(Clone, Copy)]
pub struct Header<'b> {
    number: u32,
    brings: Parts,
    _brought: PhantomData<&'b ()>,
}

/// These are this one's until it is dropped, also when the loan is gone by then.
struct Claim<'h> {
    number: u32,
    parts: Parts,
    _brought: PhantomData<&'h ()>,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        owner::rest(self.parts);
        owner::with(|lending| lending.put_back(self.number, self.parts));
    }
}

impl<'b> Header<'b> {
    fn claim(&self, parts: Parts) -> Result<Claim<'b>, Refusal> {
        if !owner::with(|lending| lending.take_out(self.number, parts, self.brings)) {
            return Err(Refusal::InUse);
        }
        Ok(Claim { number: self.number, parts, _brought: PhantomData })
    }

    pub fn pin(&self, pin: Pin) -> Result<Loose<'b>, Refusal> {
        let claim = self.claim(Parts::pin(pin))?;
        Ok(Loose { wire: wire(pin), _claim: claim })
    }

    /// One for a driver that is written for this pin and no other.
    pub fn lend<P: Known>(&self) -> Result<Lent<'b, P>, Refusal> {
        let claim = self.claim(Parts::pin(P::PIN))?;
        // SAFETY: the claim to it is there once.
        Ok(Lent { pin: unsafe { P::steal() }, _claim: claim })
    }
}

/// A pin that the chip knows by its type. The ones that do not rest analog are not here.
pub trait Known: gpio::Pin {
    const PIN: Pin;

    /// # Safety
    ///
    /// Whoever calls it has the pin.
    unsafe fn steal() -> Peri<'static, Self>;
}

macro_rules! known {
    ($($name:ident is $pin:ident,)*) => {$(
        impl Known for $name {
            const PIN: Pin = Pin::$pin;

            unsafe fn steal() -> Peri<'static, Self> {
                // SAFETY: whoever calls it has the pin.
                unsafe { $name::steal() }
            }
        }
    )*};
}

known! {
    PA7 is A7,
    PA6 is A6,
    PA4 is A4,
    PB3 is B3,
    PB2 is B2,
    PC3 is C3,
    PB6 is Tx,
    PB7 is Rx,
    PC1 is C1,
    PC0 is C0,
}

/// It is analog again once this is dropped.
pub struct Lent<'h, P: Known> {
    pin: Peri<'static, P>,
    _claim: Claim<'h>,
}

impl<P: Known> Lent<'_, P> {
    pub fn pin(&mut self) -> Peri<'_, P> {
        self.pin.reborrow()
    }
}

impl<P: Known> Drop for Lent<'_, P> {
    fn drop(&mut self) {
        // Without a pull, which Embassy would leave.
        Flex::new(self.pin.reborrow()).set_as_input(Pull::None);
    }
}

/// How long a part of the chip may take to start. Upstream gives them 500 ms.
const PATIENCE: Duration = Duration::from_millis(500);

/// Most parts take a few microseconds, which is not worth to wait for.
fn soon(is_so: impl Fn() -> bool) -> bool {
    let start = DWT::cycle_count();
    while DWT::cycle_count().wrapping_sub(start) < 64 * 20 {
        if is_so() {
            return true;
        }
    }
    false
}

/// Waits for a part of the chip.
async fn until(is_so: impl Fn() -> bool) -> Result<(), Refusal> {
    let end = Instant::now() + PATIENCE;
    while !soon(&is_so) {
        if Instant::now() > end {
            return Err(Refusal::Broken);
        }
        Timer::after_millis(1).await;
    }
    Ok(())
}

/// The number of a pin as Embassy counts them, 16 for each port.
pub const fn place(pin: Pin) -> u8 {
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
        Pin::Speaker => B + 8,
        Pin::Light => B + 9,
    }
}

/// Right now, from an interrupt too, by the number of the pin. It already drives.
fn set_place(place: u8, is_high: bool) {
    let half = if is_high { 0 } else { 16 };
    port_of(place).bsrr().write_value(pac::gpio::regs::Bsrr(1 << (place % 16 + half)));
}

fn port_of(place: u8) -> pac::gpio::Gpio {
    match place / 16 {
        0 => pac::GPIOA,
        1 => pac::GPIOB,
        _ => pac::GPIOC,
    }
}

/// The port of a pin, and its number there.
fn port(pin: Pin) -> (pac::gpio::Gpio, u8) {
    let place = place(pin);
    (port_of(place), place % 16)
}

/// A pin that rests again once this is dropped.
struct Wire {
    flex: ManuallyDrop<Flex<'static>>,
    pin: Pin,
}

impl Deref for Wire {
    type Target = Flex<'static>;

    fn deref(&self) -> &Self::Target {
        &self.flex
    }
}

impl DerefMut for Wire {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.flex
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        match self.pin {
            Pin::Swc | Pin::Sio => owner::give_to_the_probe(self.pin),
            // An open one could turn on what it leads to.
            Pin::Speaker | Pin::Light => {
                self.flex.set_low();
                self.flex.set_as_output(Speed::Low);
            }
            _ => {
                // Embassy leaves the pull, and upstream does not.
                self.flex.set_as_input(Pull::None);
                self.flex.set_as_analog();
            }
        }
    }
}

fn wire(pin: Pin) -> Wire {
    // SAFETY: whoever calls this has the claim to the pin, which is there once.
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
            Pin::Speaker => Flex::new(PB8::steal()),
            Pin::Light => Flex::new(PB9::steal()),
        }
    };
    Wire { flex: ManuallyDrop::new(flex), pin }
}

/// A pin that does what one tells it.
pub struct Loose<'h> {
    wire: Wire,
    _claim: Claim<'h>,
}

impl Loose<'_> {
    pub const fn pin(&self) -> Pin {
        self.wire.pin
    }

    pub fn hear(&mut self, pull: Pull) {
        // An open one could turn on what it leads to.
        let is_open = pull == Pull::None && matches!(self.wire.pin, Pin::Speaker | Pin::Light);
        let pull = if is_open { Pull::Down } else { pull };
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

    /// All that the speaker plays comes out of it too, as loud and as pulses of 3.3 V, for an amplifier. It is A6 or none, for
    /// the timer of the speaker has no other pin here. Low while nothing plays.
    pub fn sound(&mut self) -> Result<(), Refusal> {
        if self.wire.pin != Pin::A6 {
            return Err(Refusal::Unable);
        }
        self.wire
            .set_as_af_unchecked(speaker::TIMER_16, AfType::output_pull(OutputType::PushPull, Speed::Low, Pull::Down));
        Ok(())
    }

    pub fn let_go(&mut self) {
        self.wire.set_as_input(Pull::None);
        self.wire.set_as_analog();
    }

    /// For one that already drives.
    pub fn set(&mut self, level: Level) {
        self.wire.set_level(level);
    }

    /// What it was told to be last, also by a row of pulses.
    pub fn told(&self) -> Level {
        self.wire.output_level()
    }

    /// What is on it, also while it drives. One that is not what it was told to be is held by somebody stronger. An analog
    /// one reads low.
    pub fn level(&self) -> Level {
        self.wire.level()
    }
}
