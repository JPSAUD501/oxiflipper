// SPDX-License-Identifier: GPL-3.0-only

//! The two buses on the header, with us as the one that asks.

use core::ops::RangeInclusive;

use embassy_stm32::{
    bind_interrupts,
    gpio::{Level, Pull, Speed},
    i2c::{self, Address, Error, I2c, Master},
    mode::Async,
    peripherals::{DMA2_CH6, DMA2_CH7, I2C3, PA6, PA7, PB3, PC0, PC1, SPI1},
    spi::{self, Mode, Spi},
    time::Hertz,
};
use embassy_time::Duration;
use oxiflipper_header::Pin;

use super::{Claim, Header, Loose, Parts, Refusal, Wire, wire};
use crate::interrupts;

bind_interrupts!(struct Interrupts {
    I2C3_EV => i2c::EventInterruptHandler<I2C3>;
    I2C3_ER => i2c::ErrorInterruptHandler<I2C3>;
});

/// I2C, with its data on C1 and its clock on C0. A transfer goes through `bus`, with addresses of 7 bits or of 10.
pub struct Chips<'h> {
    pub bus: I2c<'static, Async, Master>,
    /// Embassy leaves their pulls.
    _pins: [Wire; 2],
    _claim: Claim<'h>,
}

/// Why there is no bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBus {
    Refused(Refusal),
    /// This wire is low while nobody talks. Nothing is plugged in that pulls it up, or a chip holds it.
    Low(Pin),
}

/// What a scan heard: bit 8 is for the address 8, and so on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub chips: u128,
    /// Neither a yes nor a no, such as from a chip that held the clock for too long.
    pub unclear: u128,
}

/// The addresses that a chip can have. The others mean something else.
const ADDRESSES: RangeInclusive<u8> = 0x08..=0x77;

impl<'h> Chips<'h> {
    pub const SPEEDS: RangeInclusive<u32> = 10_000..=1_000_000;

    /// A chip has `patience` for each transfer. The pins pull a little themselves, for a wire that has nothing on it.
    pub fn new(header: &'h Header<'_>, hertz: u32, patience: Duration) -> Result<Self, NoBus> {
        if !Self::SPEEDS.contains(&hertz) {
            return Err(NoBus::Refused(Refusal::Unable));
        }
        let claim = header.claim(Parts::pins([Pin::C0, Pin::C1]).and(Parts::I2C)).map_err(NoBus::Refused)?;
        let mut pins = [Pin::C0, Pin::C1].map(wire);
        let [clock, data] = &mut pins;
        for wire in [&mut *clock, &mut *data] {
            wire.set_high();
            wire.set_as_input_output_pull(Speed::Low, Pull::Up);
        }
        // Longer than the pull needs for a wire of a meter.
        moment();
        if clock.is_low() {
            return Err(NoBus::Low(Pin::C0));
        }
        // A chip that was left in the middle of a byte holds its bit until it hears the rest of the clock.
        for _ in 0..9 {
            if data.is_high() {
                break;
            }
            clock.set_low();
            moment();
            clock.set_high();
            moment();
        }
        if data.is_low() {
            return Err(NoBus::Low(Pin::C1));
        }
        let mut config = i2c::Config::default();
        config.frequency = Hertz(hertz);
        config.timeout = patience;
        config.scl_pullup = true;
        config.sda_pullup = true;
        // SAFETY: the claim to all of them is there once.
        let bus = unsafe { I2c::new_no_dma(I2C3::steal(), PC0::steal(), PC1::steal(), Interrupts, config) };
        Ok(Self { bus, _pins: pins, _claim: claim })
    }

    /// Whether a chip says that this is its address. It is asked to take nothing.
    pub async fn is_there(&mut self, address: u8) -> Result<bool, Error> {
        match self.bus.write(Address::SevenBit(address), &[]).await {
            Ok(()) => Ok(true),
            Err(Error::Nack) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Asks every address, whatever one of them does.
    pub async fn scan(&mut self) -> Found {
        let mut found = Found::default();
        for address in ADDRESSES {
            match self.is_there(address).await {
                Ok(true) => found.chips |= 1 << address,
                Ok(false) => {}
                Err(_) => found.unclear |= 1 << address,
            }
        }
        found
    }
}

/// Half of a slow clock.
fn moment() {
    cortex_m::asm::delay(64 * 10);
}

/// SPI, with what goes out on A7, what comes in on A6 and its clock on B3. A transfer goes through `bus`, between
/// [`select`](Self::select) and [`let_go`](Self::let_go).
pub struct Chip<'h> {
    pub bus: Spi<'static, Async, spi::mode::Master>,
    select: Loose<'h>,
    _claim: Claim<'h>,
}

impl<'h> Chip<'h> {
    /// The chip gets the next speed below that there is: 32 MHz, or that divided by two until 250 kHz.
    pub const SPEEDS: RangeInclusive<u32> = 250_000..=32_000_000;

    /// Its select is most often A4, or C3 for the second one of a board with two. It is low while it is selected.
    pub fn new(header: &'h Header<'_>, select: Pin, hertz: u32, mode: Mode) -> Result<Self, Refusal> {
        if !Self::SPEEDS.contains(&hertz) {
            return Err(Refusal::Unable);
        }
        let mut select = header.pin(select)?;
        select.drive(Level::High);
        let claim = header.claim(Parts::pins([Pin::A7, Pin::A6, Pin::B3]).and(Parts::SPI))?;
        let mut config = spi::Config::default();
        config.frequency = Hertz(hertz);
        config.mode = mode;
        // SAFETY: the claim to all of them is there once, and the two channels are for transfers over SPI1.
        let bus = unsafe {
            Spi::new(
                SPI1::steal(),
                PB3::steal(),
                PA7::steal(),
                PA6::steal(),
                DMA2_CH6::steal(),
                DMA2_CH7::steal(),
                interrupts::Interrupts,
                config,
            )
        };
        Ok(Self { bus, select, _claim: claim })
    }

    pub fn select(&mut self) {
        self.select.set(Level::Low);
    }

    pub fn let_go(&mut self) {
        self.select.set(Level::High);
    }
}
