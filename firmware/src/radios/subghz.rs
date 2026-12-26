// SPDX-License-Identifier: GPL-3.0-only

//! The CC1101 inside: its wires, the country that it follows, and the clock of its time on the air. What it does is in
//! `crates/cc1101`.

#![expect(dead_code, reason = "no port uses it yet")]

use core::fmt::Write;

use cortex_m::asm;
use embassy_stm32::{
    Peri,
    gpio::{self, Flex, Output},
    peripherals::{PA1, PB2},
};
use embassy_time::Instant;
use oxiflipper_cc1101::{Airtime, DataPin, Front, Preset, Pull, Radio, Region, Wiring};
use oxiflipper_parts::identity;
use oxiflipper_services::{Text, log::Level};

use super::spi::{Bus, Inside, Pause, Ready};
use crate::log;

/// The chip for as long as one job has the bench, whatever state it is in. It is at rest as soon as nobody has it.
pub fn inside<'b>(
    bus: Bus<'b>,
    select: &'b mut Output<'static>,
    antenna: &'b mut Output<'static>,
) -> Radio<Inside<'b>> {
    let wiring = Wiring { bus, select, ready: Ready, delay: Pause };
    Radio::new(wiring, Front::Inside { switch: antenna })
}

/// Our end of the wire of the signal, to see whether it follows the chip. No timer has the pin meanwhile.
pub struct Data<'b>(Flex<'b>);

impl<'b> Data<'b> {
    pub fn new(pin: Peri<'b, PA1>) -> Self {
        Self(Flex::new(pin))
    }

    /// Of a module on the header.
    pub fn on_header(pin: Peri<'b, PB2>) -> Self {
        Self(Flex::new(pin))
    }
}

impl Drop for Data<'_> {
    fn drop(&mut self) {
        // Embassy leaves the pull, and on the header anything may be on the pin.
        self.0.set_as_input(gpio::Pull::None);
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

/// The country that this device follows, or `None` when it is not known, and then nothing is sent. The file of the phone's
/// app wins over what the factory wrote, and one that is damaged is as none.
pub fn region(factory: Option<identity::Region>, file: Option<&[u8]>) -> Option<Region> {
    file.and_then(Region::read).or(match factory {
        None => Some(Region::UNMARKED),
        Some(identity::Region::Europe) => Some(Region::EUROPE),
        Some(identity::Region::America) => Some(Region::AMERICA),
        Some(identity::Region::Japan) => Some(Region::JAPAN),
        Some(identity::Region::World) => None,
    })
}

/// There is one for the device, for both radios and for as long as it is on.
pub const fn airtime() -> Airtime {
    Airtime::new(|| Instant::now().as_millis())
}

/// Says in the log what a radio is set to, for whoever looks for a fault in a preset. `place` is "inside" or "outside".
pub fn tell<M>(place: &str, preset: &Preset<M>) {
    /// All of them do not fit in one line of the log.
    const FULL: usize = 120;
    let mut line = Text::<{ FULL + 6 }>::EMPTY;
    for (address, value) in preset.settings() {
        _ = write!(line, " {address:02X}={value:02X}");
        if line.as_str().len() >= FULL {
            log::say!(Level::Debug, "subghz", "{place}:{line}");
            line = Text::EMPTY;
        }
    }
    if !line.as_str().is_empty() {
        log::say!(Level::Debug, "subghz", "{place}:{line}");
    }
    log::say!(Level::Debug, "subghz", "{place}: power {:02X?}", preset.power());
}
