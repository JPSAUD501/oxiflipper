// SPDX-License-Identifier: GPL-3.0-only

//! A CC1101 on the header. [`open`] gives a [`Radio`] with the same states as the one inside, that takes the same rules of
//! the country and the same time on the air. What it is powered with goes with it, so nobody has to remember to turn that
//! off: whatever state it is dropped in, the chip is put to sleep and every pin is let go.
//!
//! The data pin, B2, is not part of it, because it is needed by [`Air`](crate::signals::subghz::Air) and
//! [`Standby`](crate::signals::subghz::Standby) while the chip listens or sends.

#![expect(dead_code, reason = "no port uses it yet")]

use core::convert::Infallible;

use embassy_stm32::{
    Peri,
    gpio::{Flex, Level, Output, Pull, Speed},
    pac,
    peripherals::{PA4, PA6, PA7, PB2, PB3, PC3, SPI1},
    spi,
};
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::{
    digital::{self, InputPin},
    spi::{ErrorType, SpiBus},
};
use oxiflipper_cc1101::{Board, Front, Identity, Radio, Trouble, Wiring};
use oxiflipper_header::{State, Why};

use super::{
    spi::{Bus, Pause},
    subghz::Data,
};
use crate::{
    header::five_volts::{self, Feed},
    held::Held,
    power,
    shared::Supply,
};

/// What a module is on, for as long as one job has the bench and the header.
pub struct Parts<'b> {
    pub spi: Peri<'b, SPI1>,
    pub a7: Peri<'b, PA7>,
    pub a6: Peri<'b, PA6>,
    pub a4: Peri<'b, PA4>,
    pub b3: Peri<'b, PB3>,
    pub c3: Peri<'b, PC3>,
    /// A module can live on the 3.3 V of pin 9, and nobody may turn them off meanwhile.
    pub supply: &'b mut Supply,
}

/// How the module is wired. The rest is the same for all of them: its bus on pins 2, 3 and 5, and its data on 6.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Select {
    /// The usual way. The amplifier of an E07 is on pin 7, with its lights, and is on while the chip sends. It counts for the
    /// power that a band allows, so whoever says that there is one makes the chip send with less.
    Pin4 { has_amplifier: bool },
    /// Another module is on the same bus and has pin 4, which stays high so that it keeps quiet.
    Pin7,
}

/// Why there is no module to work with, or none any more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    /// It does not answer, and pin 1 has no 5 V.
    NoFiveVolts(Why),
    /// [`Trouble::Absent`] is no module, or one that was pulled out. [`Trouble::Stranger`] is something else in its place, and
    /// with [`Trouble::DataPin`] its data does not come out on pin 6.
    Chip(Trouble),
}

impl Problem {
    /// The same for a step that failed later, while the [`Radio`] of the [`open`] is still there.
    pub fn of(trouble: Trouble) -> Self {
        match (trouble, five_volts::state()) {
            (Trouble::Absent, State::Failed(why)) => Self::NoFiveVolts(why),
            _ => Self::Chip(trouble),
        }
    }
}

/// How long the charger may take. It gives up by itself after five tries, which is sooner.
const PATIENCE: Duration = Duration::from_secs(3);
/// From the 5 V to a module that answers. Upstream asks at once. How long the regulator of a module takes is written
/// nowhere, so this is Assumed.
const STARTS_WITHIN: Duration = Duration::from_millis(50);
const PAUSE: Duration = Duration::from_millis(5);

/// Turns the 5 V on, looks for the module, and gives its chip at rest. Nothing goes on the air.
///
/// A module that lives on the 3.3 V is found too, also when the 5 V fail: that only matters when nobody answers. With no
/// module it takes as long as the 5 V do and [`STARTS_WITHIN`] more. Dropped halfway, it leaves nothing on.
pub async fn open<'b>(
    parts: Parts<'b>,
    data: Peri<'_, PB2>,
    select: Select,
) -> Result<(Radio<Outside<'b>>, Identity), Problem> {
    const SPEED: Speed = Speed::Low;
    let Parts { spi, a7, a6, a4, b3, c3, supply } = parts;
    let (select, amplifier, quiet) = match select {
        Select::Pin4 { has_amplifier } => {
            (Output::new(a4, Level::High, SPEED), has_amplifier.then(|| Output::new(c3, Level::Low, SPEED)), None)
        }
        Select::Pin7 => (Output::new(c3, Level::High, SPEED), None, Some(Output::new(a4, Level::High, SPEED))),
    };
    let bus = Line { bus: Bus::on_header(spi, b3, a7, a6), _pulls: NoPulls, _quiet: quiet, _power: Power::new(supply) };
    let wiring = Wiring { bus, select, ready: Ready, delay: Pause };
    let mut radio = Radio::new(wiring, Front::Header { amplifier });

    let mut data = Data::on_header(data);
    let mut end = Instant::now() + PATIENCE;
    while five_volts::state() == State::Off && Instant::now() < end {
        Timer::after(PAUSE).await;
    }
    end = Instant::now() + STARTS_WITHIN;
    loop {
        match radio.check(&mut data) {
            Ok(identity) => return Ok((radio, identity)),
            Err(trouble) if Instant::now() > end => return Err(Problem::of(trouble)),
            Err(_) => Timer::after(PAUSE).await,
        }
    }
}

/// What the driver of a module has.
pub struct Outside<'b>(core::marker::PhantomData<&'b ()>);

impl<'b> Board for Outside<'b> {
    type Bus = Line<'b>;
    type Output = Output<'b>;
    type Input = Ready;
    type Delay = Pause;
}

/// The bus, and all that has to be there for somebody to answer on it. They go in this order.
pub struct Line<'b> {
    bus: Bus<'b>,
    _pulls: NoPulls,
    _quiet: Option<Output<'b>>,
    _power: Power<'b>,
}

/// What keeps the module on.
struct Power<'b> {
    _five_volts: Feed,
    /// The charger makes noise, and upstream has it quiet as well while a radio works.
    _no_charging: Held,
    _three_volts: &'b mut Supply,
}

impl<'b> Power<'b> {
    fn new(supply: &'b mut Supply) -> Self {
        Self { _five_volts: Feed::new(), _no_charging: power::pause_charging(), _three_volts: supply }
    }
}

/// Embassy leaves the pulls of A6 and of the clock when it lets go of the bus.
struct NoPulls;

impl Drop for NoPulls {
    fn drop(&mut self) {
        // SAFETY: the bus had both pins, and is gone by now. The turn with them is not.
        let (input, clock) = unsafe { (PA6::steal(), PB3::steal()) };
        Flex::new(input).set_as_input(Pull::None);
        Flex::new(clock).set_as_input(Pull::None);
    }
}

impl ErrorType for Line<'_> {
    type Error = spi::Error;
}

impl SpiBus for Line<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> Result<(), spi::Error> {
        self.bus.read(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), spi::Error> {
        self.bus.write(bytes)
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), spi::Error> {
        self.bus.transfer(read, write)
    }

    fn transfer_in_place(&mut self, bytes: &mut [u8]) -> Result<(), spi::Error> {
        self.bus.transfer_in_place(bytes)
    }

    fn flush(&mut self) -> Result<(), spi::Error> {
        self.bus.flush()
    }
}

/// A6, which the bus has. Its pull keeps it high while nobody is there.
pub struct Ready;

impl digital::ErrorType for Ready {
    type Error = Infallible;
}

impl InputPin for Ready {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        Ok(pac::GPIOA.idr().read().idr(6) == pac::gpio::vals::Idr::High)
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
    }
}
