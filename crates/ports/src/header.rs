// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_design::Text;

use crate::Permit;

/// Who has something, by the name that the person knows it by.
pub type Holder = Text<32>;

/// Something else has the pins, the port or the cable. The name can be empty, when it gave none.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Taken {
    pub by: Holder,
    /// It is a program on the cable, and not something on the pins.
    pub is_cable: bool,
}

/// One of the eight pins of the header that nothing in the device uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Pin {
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    C1,
    C0,
}

impl Pin {
    pub const ALL: [Self; 8] = [Self::A7, Self::A6, Self::A4, Self::B3, Self::B2, Self::C3, Self::C1, Self::C0];

    /// As on the case.
    pub const fn number(self) -> u8 {
        match self {
            Self::A7 => 2,
            Self::A6 => 3,
            Self::A4 => 4,
            Self::B3 => 5,
            Self::B2 => 6,
            Self::C3 => 7,
            Self::C1 => 15,
            Self::C0 => 16,
        }
    }

    pub fn numbered(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|pin| u32::from(pin.number()) == number)
    }

    /// Its place in a set of pins.
    pub const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// Whether its voltage can be measured.
    pub const fn measures(self) -> bool {
        !matches!(self, Self::B3 | Self::B2)
    }

    /// Whether there is a timer that can make a wave on it.
    pub const fn makes_waves(self) -> bool {
        matches!(self, Self::A7 | Self::A4)
    }
}

/// What a pin is made to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drives {
    High,
    Low,
    Wave {
        /// From 1 to 200,000.
        hertz: u32,
        /// How much of the time it is high, in percent.
        pulse: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Pull {
    #[default]
    None,
    Up,
    Down,
}

/// What one of the 18 holes does right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Use {
    /// Nobody looked yet.
    #[default]
    Unknown,
    Free,
    High,
    Low,
    Wave,
    /// A module, a tool or a program has it.
    InUse,
    On,
    Off,
    Ground,
}

/// The pins of the header.
pub trait Pins {
    /// From hole 1 to 18.
    fn uses(&self) -> [Use; 18];

    /// Takes a set of [`Pin::bit`]. What has one of them makes room only when the person said so.
    fn take(&mut self, pins: u8, takes_over: bool) -> Result<(), Taken>;

    fn drive(&mut self, pin: Pin, to: Drives);

    /// Only reads it from now on. Its changes are counted from zero.
    fn listen(&mut self, pin: Pin, pull: Pull);

    fn is_high(&self, pin: Pin) -> bool;

    /// Since [`Pins::listen`]. Of a pin with no interrupt, the driver counts those that it sees by looking.
    fn changes(&self, pin: Pin) -> u32;

    /// In hundredths of a volt. Only a pin that [measures](Pin::measures) has any.
    fn poll_volts(&mut self, cx: &mut Context<'_>, pin: Pin) -> Poll<Option<u16>>;

    /// Lets go of all that were taken: each is free again, with nothing on it.
    fn rest(&mut self);
}

/// Some pins, until this is dropped.
pub struct HeldPins<'p> {
    pins: &'p mut dyn Pins,
}

impl<'p> HeldPins<'p> {
    pub fn take(pins: &'p mut dyn Pins, which: u8, takes_over: bool) -> Result<Self, Taken> {
        pins.take(which, takes_over)?;
        Ok(Self { pins })
    }

    pub fn drive(&mut self, pin: Pin, to: Drives, _permit: &dyn Permit) {
        self.pins.drive(pin, to);
    }

    pub fn listen(&mut self, pin: Pin, pull: Pull) {
        self.pins.listen(pin, pull);
    }

    pub fn is_high(&self, pin: Pin) -> bool {
        self.pins.is_high(pin)
    }

    pub fn changes(&self, pin: Pin) -> u32 {
        self.pins.changes(pin)
    }

    pub async fn volts(&mut self, pin: Pin) -> Option<u16> {
        poll_fn(|cx| self.pins.poll_volts(cx, pin)).await
    }
}

impl Drop for HeldPins<'_> {
    fn drop(&mut self) {
        self.pins.rest();
    }
}

/// 5 V on pin 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Supply {
    #[default]
    Off,
    On,
    Failed(Fault),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fault {
    TooMuchCurrent,
    BatteryLow,
    /// The charger cannot give 5 V while the cable charges the battery.
    Charging,
}

/// The 5 V that the header gives. It stays as it is when a job ends, because a board is often left working on it.
pub trait Power {
    fn supply(&self) -> Supply;

    /// Turns it on, and says whether it came. It is there, or it is off with a reason.
    fn poll_on(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Fault>>;

    fn turn_off(&mut self);
}

impl dyn Power + '_ {
    pub async fn turn_on(&mut self, _permit: &dyn Permit) -> Result<(), Fault> {
        poll_fn(|cx| self.poll_on(cx)).await
    }
}

/// What looks for an expansion module on the header.
pub trait Modules {
    fn is_connected(&self) -> bool;
}
