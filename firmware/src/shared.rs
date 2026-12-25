// SPDX-License-Identifier: GPL-3.0-only

//! Every part that more than one driver uses, each with its own turns.

#![expect(dead_code, reason = "no driver yet for the radios, the header and the card")]

use embassy_stm32::{
    Peri,
    gpio::{Output, OutputOpenDrain},
    mode::Async,
    pac,
    peripherals::*,
    spi::{Config, Spi, mode::Master},
    time::Hertz,
};

use crate::{
    bench::{Bench, Silent},
    bus::Bus,
    turns::{Rest, Turns, reset, stop},
};

/// Whoever needs two of them at once takes them from the top down, so that no two wait for each other.
pub struct Shared {
    pub bench: Turns<Bench>,
    pub serial: Turns<Serial>,
    pub low_power_serial: Turns<LowPowerSerial>,
    pub speaker: Turns<Speaker>,
    pub supply: Turns<Supply>,
    pub display_and_card: Turns<DisplayAndCard>,
    pub bus: Bus,
}

/// TX and RX of the header. Apart from the bench, so that a GPS can tell a radio where it is.
pub struct Serial {
    pub tx: Peri<'static, PB6>,
    pub rx: Peri<'static, PB7>,
    /// For RX, or for A7, which has the same number. TX has none, because its line is a key's.
    pub line_7: Peri<'static, EXTI7>,
    pub port: Peri<'static, USART1>,
    pub dma: Peri<'static, DMA1_CH6>,
}

impl Rest for Serial {
    fn rest(&mut self) {
        stop(pac::DMA1, [5]);
        reset(&mut self.port);
    }
}

/// C1 and C0 of the header, as a serial port or as I2C.
pub struct LowPowerSerial {
    pub c1: Peri<'static, PC1>,
    pub line_1: Peri<'static, EXTI1>,
    pub c0: Peri<'static, PC0>,
    pub line_0: Peri<'static, EXTI0>,
    pub port: Peri<'static, LPUART1>,
    pub i2c: Peri<'static, I2C3>,
    pub dma: Peri<'static, DMA1_CH7>,
}

impl Rest for LowPowerSerial {
    fn rest(&mut self) {
        stop(pac::DMA1, [6]);
        reset(&mut self.port);
        reset(&mut self.i2c);
    }
}

/// No current goes through it while the pin is low.
pub struct Speaker {
    pub timer: Peri<'static, TIM16>,
    pub pin: Silent<PB8>,
}

impl Rest for Speaker {
    fn rest(&mut self) {
        reset(&mut self.timer);
        self.pin.rest();
    }
}

/// The 3.3 V of the header and of the SD card, which are on unless somebody has this.
pub struct Supply(pub OutputOpenDrain<'static>);

impl Rest for Supply {
    fn rest(&mut self) {
        self.0.set_high();
    }
}

/// SPI2. Each of the two sets its own speed when its turn comes, and holds its own select low while it talks.
pub struct DisplayAndCard {
    pub spi: Spi<'static, Async, Master>,
    pub display: Output<'static>,
    pub card: Output<'static>,
}

impl DisplayAndCard {
    /// Up to 32 MHz.
    pub fn set_speed(&mut self, speed: Hertz) {
        let mut config = Config::default();
        config.frequency = speed;
        defmt::unwrap!(self.spi.set_config(&config));
    }
}

impl Rest for DisplayAndCard {
    fn rest(&mut self) {
        // At most the four bytes that it still has, of a transfer that nobody waits for any more.
        while pac::SPI2.sr().read().bsy() {}
        self.display.set_high();
        self.card.set_high();
    }
}
