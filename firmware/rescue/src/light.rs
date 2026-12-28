// SPDX-License-Identifier: GPL-3.0-only

//! The light, which says what goes on also when the display does not work, the one behind the display, and the charger,
//! which turns the device off.

use oxiflipper_design::Color;
use oxiflipper_parts::{charger, engine, light};
use stm32_metapac::{
    I2C1, RCC,
    i2c::{
        regs::{Isr, Timingr},
        vals::Autoend,
    },
    rcc::vals::I2csel,
};

use crate::{
    clock::{self, wait},
    pins::{self, I2C_CLOCK, I2C_DATA},
};

pub struct Light(());

impl Light {
    /// A device whose light does not answer works in the dark.
    pub fn start() -> Self {
        listen();
        _ = write(light::ADDRESS, light::RESET);
        for change in light::START {
            _ = write(light::ADDRESS, change);
        }
        wait(light::READY_AFTER as u32 * 1000);
        Self(())
    }

    pub fn show(&mut self, color: Option<Color>) {
        for change in light::color(color, 100) {
            _ = write(light::ADDRESS, change);
        }
    }

    /// White and blue by turns, which nothing else has. It goes on without this program.
    pub fn show_recovery(&mut self) {
        for change in light::RECOVERY {
            _ = write(light::ADDRESS, change);
        }
    }

    /// Ends that, so that [`show`](Self::show) counts again.
    pub fn end_recovery(&mut self) {
        _ = write(light::ADDRESS, engine::BY_REGISTER);
    }

    /// The one behind the display, from 0 to 255.
    pub fn show_display(&mut self, level: u8) {
        _ = write(light::ADDRESS, light::display(level));
    }
}

/// Takes the battery away. With a cable in, the device stays on, and this comes back.
pub fn turn_off() {
    listen();
    _ = write(charger::ADDRESS, charger::TURN_OFF);
    wait(1_000_000);
}

/// The bus is as after a reset. What the light shows stays.
pub(crate) fn forget() {
    for is_reset in [true, false] {
        RCC.apb1rstr1().modify(|w| w.set_i2c1rst(is_reset));
    }
    RCC.apb1enr1().modify(|w| w.set_i2c1en(false));
    RCC.ccipr().modify(|w| w.set_i2c1sel(I2csel::Pclk1));
}

/// The wires have resistors of their own that pull them up.
fn listen() {
    const FUNCTION: u8 = 4;
    pins::wake();
    clock::start_16();
    I2C_DATA.drive_low_only(true);
    I2C_CLOCK.drive_low_only(true);
    // Whoever was cut in the middle of an answer still waits for the rest of its beats.
    for _ in 0..9 {
        for is_high in [false, true] {
            I2C_CLOCK.set(is_high);
            wait(5);
        }
    }
    RCC.ccipr().modify(|w| w.set_i2c1sel(I2csel::Hsi));
    RCC.apb1enr1().modify(|w| w.set_i2c1en(true));
    for is_reset in [true, false] {
        RCC.apb1rstr1().modify(|w| w.set_i2c1rst(is_reset));
    }
    // 100 kHz from 16 MHz, as in the table of RM0434.
    I2C1.timingr().write_value(Timingr(0x3042_0f13));
    I2C1.cr1().write(|w| w.set_pe(true));
    I2C_CLOCK.share(FUNCTION);
    I2C_DATA.share(FUNCTION);
}

struct NoAnswer;

fn write(address: u8, change: [u8; 2]) -> Result<(), NoAnswer> {
    /// In steps of 10 µs. A byte takes 90.
    const PATIENCE: usize = 100;
    let until = |is_there: fn(Isr) -> bool| {
        for _ in 0..PATIENCE {
            let state = I2C1.isr().read();
            if state.nackf() {
                return Err(NoAnswer);
            }
            if is_there(state) {
                return Ok(());
            }
            wait(10);
        }
        Err(NoAnswer)
    };
    I2C1.icr().write(|w| {
        w.set_stopcf(true);
        w.set_nackcf(true);
    });
    I2C1.cr2().write(|w| {
        w.set_sadd(u16::from(address) << 1);
        w.set_nbytes(change.len() as u8);
        w.set_autoend(Autoend::Automatic);
        w.set_start(true);
    });
    for byte in change {
        until(|state| state.txis())?;
        I2C1.txdr().write(|w| w.set_txdata(byte));
    }
    until(|state| state.stopf())
}
