// SPDX-License-Identifier: GPL-3.0-only

//! A CC1101 on the header. [`open`] gives a [`Radio`] with the same states as the one inside, that takes the same rules of
//! the country and the same time on the air. With a [`Half`](crate::ports::radio::half::Half) around it, it is the other side
//! of [`SubGhz`](crate::ports::radio::SubGhz). What it is powered with goes with it, so nobody has to remember to turn that
//! off: whatever state it is dropped in, the chip is put to sleep and nothing drives the pins any more.
//!
//! There is a radio whether somebody answers or not, so the job finds a module that is plugged in later. Until then every
//! step ends with [`Trouble::Absent`].
//!
//! A job asks the owner of the header for [`Select::pins`]. It asks without the 5 V, because [`open`] turns them on: a loan
//! with them is lost when they fail, and a module that lives on the 3.3 V works all the same. While it has the module it
//! also waits for [`Loan::lost`](crate::header::owner::Loan::lost), and drops everything here when that comes.

#![expect(dead_code, reason = "no job uses the radio yet")]

use core::{convert::Infallible, future::poll_fn, task::Poll};

use embassy_stm32::{
    Peri,
    gpio::{Level, Output, Speed},
    pac,
    peripherals::{PA4, PA6, PA7, PB2, PB3, PC3},
    spi,
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use embedded_hal::{
    digital::{self, InputPin},
    spi::{ErrorType, SpiBus},
};
use oxiflipper_cc1101::{Board, Front, Identity, Radio, Trouble, Wiring};
use oxiflipper_header::{Parts, Pin, State, Why};

use super::{
    spi::{Bus, HeaderWires, Pause},
    subghz::Data,
};
use crate::{
    header::{
        Header, Lent, Refusal,
        five_volts::{self, Feed},
    },
    held::Held,
    power,
    shared::Supply,
};

/// How the module is wired. The rest is the same for all of them: its bus on pins 2, 3 and 5, and its data on 6.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Select {
    /// The usual way. The amplifier of an E07 is on pin 7, with its lights, and is on while the chip sends. It counts for the
    /// power that a band allows, so whoever says that there is one makes the chip send with less. Without one, pin 7 is
    /// somebody else's.
    Pin4 { has_amplifier: bool },
    /// Another module is on the same bus and has pin 4, which stays high so that it keeps quiet.
    Pin7,
}

impl Select {
    /// What to ask the owner of the header for. The rest of what a job needs is on the bench.
    pub const fn pins(self) -> Parts {
        let always = Parts::pins([Pin::A7, Pin::A6, Pin::A4, Pin::B3, Pin::B2]);
        match self {
            Self::Pin4 { has_amplifier: false } => always,
            Self::Pin4 { has_amplifier: true } | Self::Pin7 => always.and(Parts::pin(Pin::C3)),
        }
    }
}

/// All that a module is on, apart by who has it: the bus is made together with the one inside, the [`Radio`] selects, and
/// the pin of the signal goes to a [`DataWire`](crate::ports::radio::wire::DataWire).
pub struct Socket<'h> {
    pub bus: BusPins<'h>,
    pub select: SelectPins<'h>,
    pub data: Lent<'h, PB2>,
}

pub struct BusPins<'h> {
    a7: Lent<'h, PA7>,
    a6: Lent<'h, PA6>,
    b3: Lent<'h, PB3>,
}

impl BusPins<'_> {
    pub fn wires(&mut self) -> HeaderWires<'_> {
        HeaderWires { clock: self.b3.pin(), output: self.a7.pin(), input: self.a6.pin() }
    }
}

pub struct SelectPins<'h> {
    a4: Lent<'h, PA4>,
    pin_7: Seventh<'h>,
}

enum Seventh<'h> {
    SomebodyElses,
    Amplifier(Lent<'h, PC3>),
    Select(Lent<'h, PC3>),
}

impl<'h> Socket<'h> {
    /// Out of a loan of [`Select::pins`].
    pub fn of(header: &Header<'h>, select: Select) -> Result<Self, Refusal> {
        let pin_7 = match select {
            Select::Pin4 { has_amplifier: false } => Seventh::SomebodyElses,
            Select::Pin4 { has_amplifier: true } => Seventh::Amplifier(header.lend()?),
            Select::Pin7 => Seventh::Select(header.lend()?),
        };
        Ok(Self {
            bus: BusPins { a7: header.lend()?, a6: header.lend()?, b3: header.lend()? },
            select: SelectPins { a4: header.lend()?, pin_7 },
            data: header.lend()?,
        })
    }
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

/// Turns the 5 V on, looks for the module, and gives its chip at rest, with what answered. Nothing goes on the air. The bus
/// is the second one of [`Wires::for_both`](super::spi::Wires::for_both).
///
/// A module that lives on the 3.3 V is found too, also when the 5 V fail: that only matters when nobody answers. With no
/// module it takes as long as the 5 V do and [`STARTS_WITHIN`] more. Its power stays on, for one that is plugged in after
/// that. Dropped halfway, it leaves nothing on.
///
/// Nobody may turn the 3.3 V off meanwhile, so it takes the turn with them too.
pub async fn open<'b>(
    bus: Bus<'b>,
    pins: &'b mut SelectPins<'_>,
    data: Peri<'_, PB2>,
    supply: &'b mut Supply,
) -> (Radio<Outside<'b>>, Result<Identity, Problem>) {
    const SPEED: Speed = Speed::Low;
    let pin_4 = Output::new(pins.a4.pin(), Level::High, SPEED);
    let (select, amplifier, quiet) = match &mut pins.pin_7 {
        Seventh::SomebodyElses => (pin_4, None, None),
        Seventh::Amplifier(pin) => (pin_4, Some(Output::new(pin.pin(), Level::Low, SPEED)), None),
        Seventh::Select(pin) => (Output::new(pin.pin(), Level::High, SPEED), None, Some(pin_4)),
    };
    let power = Power::new(supply);
    // Whether they are there or not, somebody may answer.
    let _ = with_timeout(PATIENCE, power.settled()).await;
    let wiring = Wiring { bus: Line { bus, _quiet: quiet, _power: power }, select, ready: Ready, delay: Pause };
    let mut radio = Radio::new(wiring, Front::Header { amplifier });

    let mut data = Data::on_header(data);
    let end = Instant::now() + STARTS_WITHIN;
    loop {
        match radio.check(&mut data) {
            Ok(identity) => return (radio, Ok(identity)),
            Err(trouble) if Instant::now() > end => return (radio, Err(Problem::of(trouble))),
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
    _quiet: Option<Output<'b>>,
    _power: Power<'b>,
}

/// What keeps the module on.
struct Power<'b> {
    five_volts: Feed,
    /// The charger makes noise, and upstream has it quiet as well while a radio works.
    _no_charging: Held,
    _three_volts: &'b mut Supply,
}

impl<'b> Power<'b> {
    fn new(supply: &'b mut Supply) -> Self {
        Self { five_volts: Feed::new(), _no_charging: power::pause_charging(), _three_volts: supply }
    }

    /// Until the 5 V are there, or have failed.
    async fn settled(&self) {
        poll_fn(|context| {
            if self.five_volts.is_there(Some(context.waker())) || five_volts::state() != State::Off {
                return Poll::Ready(());
            }
            Poll::Pending
        })
        .await;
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
