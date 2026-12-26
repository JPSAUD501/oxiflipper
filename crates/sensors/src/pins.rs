// SPDX-License-Identifier: GPL-3.0-only

use crate::{Address, Bus, Kind};

/// A pin of the header that can have a sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    A7,
    A6,
    A4,
    B3,
    B2,
    C3,
    Swc,
    Sio,
    Tx,
    Rx,
    C1,
    C0,
    /// The one of the iButton, which has a resistor to 3.3 V of its own.
    OneWire,
}

/// The clock of I2C.
pub const I2C_CLOCK: Pin = Pin::C0;
/// The data of I2C.
pub const I2C_DATA: Pin = Pin::C1;
/// From the chip to the Flipper. There is no pin for the other direction, because no thermocouple listens. So
/// [`Pin::A7`], which has it on other modules, is free, and it is the pin that Unitemp first offers to select a chip.
pub const SPI_IN: Pin = Pin::A6;
/// The clock of SPI.
pub const SPI_CLOCK: Pin = Pin::B3;

impl Pin {
    pub const ALL: [Self; 13] = [
        Self::A7,
        Self::A6,
        Self::A4,
        Self::B3,
        Self::B2,
        Self::C3,
        Self::Swc,
        Self::Sio,
        Self::Tx,
        Self::Rx,
        Self::C1,
        Self::C0,
        Self::OneWire,
    ];

    /// The number beside it on the case. It is also what the file has.
    pub const fn number(self) -> u8 {
        match self {
            Self::A7 => 2,
            Self::A6 => 3,
            Self::A4 => 4,
            Self::B3 => 5,
            Self::B2 => 6,
            Self::C3 => 7,
            Self::Swc => 10,
            Self::Sio => 12,
            Self::Tx => 13,
            Self::Rx => 14,
            Self::C1 => 15,
            Self::C0 => 16,
            Self::OneWire => 17,
        }
    }

    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|pin| pin.number() == number)
    }

    /// What is printed beside it on the case.
    pub const fn label(self) -> &'static str {
        match self {
            Self::A7 => "A7",
            Self::A6 => "A6",
            Self::A4 => "A4",
            Self::B3 => "B3",
            Self::B2 => "B2",
            Self::C3 => "C3",
            Self::Swc => "SWC",
            Self::Sio => "SIO",
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::C1 => "C1",
            Self::C0 => "C0",
            Self::OneWire => "1W",
        }
    }
}

/// Where a sensor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    SingleWire {
        pin: Pin,
    },
    OneWire {
        pin: Pin,
        address: Address,
    },
    /// On [`I2C_CLOCK`] and [`I2C_DATA`], both pulled up, with an address in 7 bits.
    I2c {
        address: u8,
    },
    /// On [`SPI_CLOCK`] and [`SPI_IN`].
    Spi {
        select: Pin,
    },
}

impl Place {
    pub const fn bus(&self) -> Bus {
        match self {
            Self::SingleWire { .. } => Bus::SingleWire,
            Self::OneWire { .. } => Bus::OneWire,
            Self::I2c { .. } => Bus::I2c,
            Self::Spi { .. } => Bus::Spi,
        }
    }

    /// Whether another sensor on this bus may use the pin as well, or None when this one does not use it.
    fn shares(&self, pin: Pin, bus: Bus) -> Option<bool> {
        match *self {
            Self::SingleWire { pin: own } => (own == pin).then_some(false),
            Self::OneWire { pin: own, .. } => (own == pin).then_some(bus == Bus::OneWire),
            Self::I2c { .. } => is_of_i2c(pin).then_some(bus == Bus::I2c),
            Self::Spi { select } => {
                if select == pin {
                    Some(false)
                } else {
                    is_of_spi(pin).then_some(bus == Bus::Spi)
                }
            }
        }
    }
}

const fn is_of_i2c(pin: Pin) -> bool {
    matches!(pin, I2C_CLOCK | I2C_DATA)
}

const fn is_of_spi(pin: Pin) -> bool {
    matches!(pin, SPI_CLOCK | SPI_IN)
}

fn is_free(pin: Pin, bus: Bus, others: impl IntoIterator<Item = Place>) -> bool {
    others.into_iter().all(|other| other.shares(pin, bus) != Some(false))
}

/// Whether the pins that a bus always has are free for one more sensor, beside those that are there.
///
/// Unitemp locks these pins for SPI and never looks whether somebody has them, so there a thermocouple can take a pin
/// that another sensor uses.
pub fn is_room(bus: Bus, others: impl IntoIterator<Item = Place> + Clone) -> bool {
    match bus {
        Bus::SingleWire | Bus::OneWire => true,
        Bus::I2c => [I2C_CLOCK, I2C_DATA].into_iter().all(|pin| is_free(pin, bus, others.clone())),
        Bus::Spi => [SPI_CLOCK, SPI_IN].into_iter().all(|pin| is_free(pin, bus, others.clone())),
    }
}

/// The pins that a person can choose for one more sensor, beside those that are there: its data, or on SPI the pin that
/// selects it. On I2C there is nothing to choose.
pub fn choices(bus: Bus, others: impl IntoIterator<Item = Place> + Clone) -> impl Iterator<Item = Pin> {
    let is_any = bus != Bus::I2c && is_room(bus, others.clone());
    Pin::ALL.into_iter().filter(move |&pin| {
        // No two chips can be selected by one pin, although they share the others.
        let is_own = bus == Bus::Spi && is_of_spi(pin);
        is_any && !is_own && is_free(pin, bus, others.clone())
    })
}

/// A kind of sensor in a place where it can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wiring {
    kind: Kind,
    place: Place,
}

impl Wiring {
    /// None when this kind is on another bus, cannot have this address, or would be selected by a pin that its bus needs.
    pub fn new(kind: Kind, place: Place) -> Option<Self> {
        let is_possible = match (kind.addresses(), place) {
            (Some(addresses), Place::I2c { address }) => addresses.contains(&address),
            (None, Place::Spi { select }) if is_of_spi(select) => false,
            (None, place) => place.bus() == kind.bus(),
            (Some(_), _) => false,
        };
        is_possible.then_some(Self { kind, place })
    }

    pub const fn kind(&self) -> Kind {
        self.kind
    }

    pub const fn place(&self) -> Place {
        self.place
    }
}
