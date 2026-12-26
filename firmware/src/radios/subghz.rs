// SPDX-License-Identifier: GPL-3.0-only

//! The CC1101 inside, and its wires. What it does is in `crates/cc1101`.

#![expect(dead_code, reason = "no port uses it yet")]

use cortex_m::asm;
use embassy_stm32::{
    Peri,
    gpio::{self, Flex, Output},
    peripherals::PA1,
};
use oxiflipper_cc1101::{DataPin, Front, Pull, Radio, Wiring};

pub use super::spi::{Inside, Wires};
use super::spi::{Pause, Ready};

/// The chip for as long as one job has the bench, whatever state it is in. It is at rest as soon as nobody has it.
pub fn inside<'b>(
    wires: Wires<'b>,
    select: &'b mut Output<'static>,
    antenna: &'b mut Output<'static>,
) -> Radio<Inside<'b>> {
    let wiring = Wiring { bus: wires.for_subghz(), select, ready: Ready, delay: Pause };
    Radio::new(wiring, Front::Inside { switch: antenna })
}

/// Our end of the wire of the signal, to see whether it follows the chip. No timer has the pin meanwhile.
pub struct Data<'b>(Flex<'b>);

impl<'b> Data<'b> {
    pub fn new(pin: Peri<'b, PA1>) -> Self {
        Self(Flex::new(pin))
    }
}

impl DataPin for Data<'_> {
    fn is_high(&mut self, pull: Pull) -> bool {
        /// The weak pull has 40 kOhm, and moves a wire that nobody drives in about 2 us.
        const TEN_MICROSECONDS: u32 = 640;
        self.0.set_as_input(match pull {
            Pull::Up => gpio::Pull::Up,
            Pull::Down => gpio::Pull::Down,
        });
        asm::delay(TEN_MICROSECONDS);
        self.0.is_high()
    }
}
