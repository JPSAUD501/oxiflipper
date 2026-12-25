// SPDX-License-Identifier: GPL-3.0-only

//! The I2C bus inside the device, with the light, the charger and the gauge on it. They take turns for one transfer at
//! a time, so that none waits while another thinks.

use embassy_stm32::{
    Peri, bind_interrupts,
    i2c::{self, Error, I2c, Master},
    mode::Async,
    pac,
    peripherals::{I2C1, PA9, PA10},
    time::Hertz,
};
use embassy_time::Duration;

use crate::turns::{Rest, Turns};

bind_interrupts!(struct Interrupts {
    I2C1_EV => i2c::EventInterruptHandler<I2C1>;
    I2C1_ER => i2c::ErrorInterruptHandler<I2C1>;
});

pub struct Wires {
    pub i2c: Peri<'static, I2C1>,
    pub clock: Peri<'static, PA9>,
    pub data: Peri<'static, PA10>,
}

pub struct Bus(Turns<Lines>);

struct Lines(I2c<'static, Async, Master>);

impl Bus {
    pub fn new(wires: Wires, speed: Hertz) -> Self {
        let mut config = i2c::Config::default();
        config.frequency = speed;
        config.timeout = Duration::from_millis(50);
        Self(Turns::new(Lines(I2c::new_no_dma(wires.i2c, wires.clock, wires.data, Interrupts, config))))
    }

    /// A register, and what goes there.
    pub async fn write(&self, address: u8, bytes: &[u8]) -> Result<(), Error> {
        self.0.take().await.0.write(address, bytes).await
    }

    pub async fn read<const LENGTH: usize>(&self, address: u8, register: u8) -> Result<[u8; LENGTH], Error> {
        let mut bytes = [0; LENGTH];
        self.0.take().await.0.write_read(address, &[register], &mut bytes).await?;
        Ok(bytes)
    }
}

impl Rest for Lines {
    /// Off and on again, it lets go of the bus in the middle of a transfer that nobody waits for any more. The chip at the
    /// other end may not: see docs/architecture/hardware.md before the first driver that drops one.
    fn rest(&mut self) {
        if pac::I2C1.isr().read().busy() {
            pac::I2C1.cr1().modify(|w| w.set_pe(false));
            while pac::I2C1.cr1().read().pe() {}
            pac::I2C1.cr1().modify(|w| w.set_pe(true));
        }
    }
}
