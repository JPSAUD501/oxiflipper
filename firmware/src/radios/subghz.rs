// SPDX-License-Identifier: GPL-3.0-only

//! The CC1101 inside, and its wires. What it does is in `crates/cc1101`.

#![expect(dead_code, reason = "no port uses it yet")]

use core::fmt::Write;

use cortex_m::asm;
use embassy_stm32::{
    Peri,
    gpio::{self, Flex, Level, Output},
    pac::{GPIOA, GPIOB},
    peripherals::{PA1, PB2},
};
use embedded_hal::{delay::DelayNs, spi::SpiBus};
use oxiflipper_cc1101::{Board, DataPin, Front, Pull};
use oxiflipper_services::{Text, log::Level as Weight};

use super::spi::{Bus, Pause};
use crate::log;

/// A chip with its wires, the one inside or one on the header. They are one type, so that the driver is in flash once.
pub struct Wired<'b> {
    pub bus: Bus<'b>,
    pub select: Line<'b>,
    pub front: Front,
    /// The switch of the one inside, or the amplifier of a module that has one.
    pub ours: Option<Line<'b>>,
}

/// A pin that we drive.
pub enum Line<'b> {
    /// Of the bench, which has it in that state for ever.
    Lent(&'b mut Output<'static>),
    Own(Output<'b>),
}

impl Line<'_> {
    fn set(&mut self, is_high: bool) {
        let level = Level::from(is_high);
        match self {
            Self::Lent(pin) => pin.set_level(level),
            Self::Own(pin) => pin.set_level(level),
        }
    }
}

impl Board for Wired<'_> {
    fn select(&mut self, is_selected: bool) {
        self.select.set(!is_selected);
    }

    /// The bus has the pin, and a pin can be read whoever has it.
    fn is_ready(&mut self) -> bool {
        let (port, pin) = match self.front {
            Front::Inside => (GPIOB, 4),
            // Its pull keeps it high while nobody is there.
            Front::Header { .. } => (GPIOA, 6),
        };
        port.idr().read().0 >> pin & 1 == 0
    }

    fn pass(&mut self, bytes: &mut [u8]) {
        let Ok(()) = self.bus.transfer_in_place(bytes).and_then(|()| self.bus.flush());
    }

    fn pause(&mut self, microseconds: u32) {
        Pause.delay_ns(microseconds * 1_000);
    }

    fn front(&self) -> Front {
        self.front
    }

    fn steer(&mut self, is_high: bool) {
        if let Some(ours) = &mut self.ours {
            ours.set(is_high);
        }
    }
}

/// The chip for as long as one job has it, whatever it does. It is at rest as soon as nobody has it.
pub type Radio<'b> = oxiflipper_cc1101::Radio<'b, Wired<'b>>;

/// The one inside, for as long as one job has the bench.
pub fn inside<'b>(bus: Bus<'b>, select: &'b mut Output<'static>, antenna: &'b mut Output<'static>) -> Radio<'b> {
    let (select, ours) = (Line::Lent(select), Some(Line::Lent(antenna)));
    Radio::new(Wired { bus, select, front: Front::Inside, ours })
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

/// Says in the log what a radio is set to, for whoever looks for a fault in a preset: the addresses and values that it
/// writes over a reset, and its levels of power. `place` is "inside" or "outside".
pub fn tell(place: &str, changes: impl Iterator<Item = (u8, u8)>, power: &[u8; 8]) {
    /// All of them do not fit in one line of the log.
    const FULL: usize = 120;
    let mut line = Text::<{ FULL + 6 }>::EMPTY;
    for (address, value) in changes {
        _ = write!(line, " {address:02X}={value:02X}");
        if line.as_str().len() >= FULL {
            log::say!(Weight::Debug, "subghz", "{place}:{line}");
            line = Text::EMPTY;
        }
    }
    if !line.as_str().is_empty() {
        log::say!(Weight::Debug, "subghz", "{place}:{line}");
    }
    line = Text::EMPTY;
    for level in power {
        _ = write!(line, " {level:02X}");
    }
    log::say!(Weight::Debug, "subghz", "{place}: power{line}");
}
