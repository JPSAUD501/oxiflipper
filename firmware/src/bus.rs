// SPDX-License-Identifier: GPL-3.0-only

//! The I2C bus inside the device, with the light, the charger and the gauge on it. They take turns for one transfer at
//! a time, so that none waits while another thinks.

use embassy_stm32::{
    Peri, bind_interrupts,
    i2c::{self, Error, I2c, Master},
    mode::Async,
    pac::{
        GPIOA, I2C1 as REGISTERS,
        gpio::vals::{Idr, Moder, Ot},
    },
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
        // The chips keep their power over a restart, and one of them can still be in the middle of what was asked before.
        free();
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
    /// Off and on again, it lets go of the bus in the middle of a transfer that nobody waits for any more. A chip that was
    /// giving a 0 does not, until it hears the rest of the clock.
    fn rest(&mut self) {
        if REGISTERS.isr().read().busy() || is_low(DATA) {
            REGISTERS.cr1().modify(|w| w.set_pe(false));
            while REGISTERS.cr1().read().pe() {}
            moment();
            if is_low(DATA) {
                free();
                be(Moder::Alternate);
            }
            REGISTERS.cr1().modify(|w| w.set_pe(true));
        }
    }
}

/// The two wires, as pins of port A.
const CLOCK: usize = 9;
const DATA: usize = 10;

/// Gives a chip that holds the data its clock until it lets go, and then ends what it takes part in. The part is off
/// meanwhile, and its pins are plain ones after this.
fn free() {
    set(CLOCK, true);
    set(DATA, true);
    be(Moder::Output);
    moment();
    if !is_low(DATA) {
        return;
    }
    // Eight bits, and the answer to them.
    for _ in 0..9 {
        set(CLOCK, false);
        moment();
        set(CLOCK, true);
        moment();
        if !is_low(DATA) {
            break;
        }
    }
    set(CLOCK, false);
    moment();
    set(DATA, false);
    moment();
    set(CLOCK, true);
    moment();
    set(DATA, true);
    moment();
}

fn is_low(pin: usize) -> bool {
    GPIOA.idr().read().idr(pin) == Idr::Low
}

/// High lets go of it: something else on the board pulls it up.
fn set(pin: usize, is_high: bool) {
    GPIOA.bsrr().write(|w| if is_high { w.set_bs(pin, true) } else { w.set_br(pin, true) });
}

fn be(mode: Moder) {
    // Others change the pins beside them.
    cortex_m::interrupt::free(|_| {
        for pin in [CLOCK, DATA] {
            GPIOA.otyper().modify(|w| w.set_ot(pin, Ot::OpenDrain));
            GPIOA.moder().modify(|w| w.set_moder(pin, mode));
        }
    });
}

/// Half of a slow clock.
fn moment() {
    cortex_m::asm::delay(64 * 10);
}
