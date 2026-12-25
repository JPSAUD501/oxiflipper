// SPDX-License-Identifier: GPL-3.0-only

use crate::aosong::{Aht, Am2320, Dht, pulses_to_bytes};
use crate::bosch::{Bme680, Bmp180, Bmx280};
use crate::dallas::Dallas;
use crate::machine::Machine;
use crate::sensirion::{Htu21, Scd30, Scd40, Sht30};
use crate::thermocouple::Thermocouple;
use crate::ti::{Hdc1080, Lm75};
use crate::{Kind, Place, Reading, Reply, Step, Wiring};

/// What comes after a reply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    /// Do this, and say how it went.
    Do(Step),
    Reading(Reading),
    /// It works and has nothing new, so the last reading still holds. A sensor for CO2 measures when it wants to.
    Same,
    /// The next measurement starts the chip again from nothing.
    Trouble(Trouble),
}

/// Why there is no reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nobody is there, or the wires are wrong.
    NoAnswer,
    /// What it said does not fit its checksum, or cannot be.
    Damaged,
    /// A chip answers at this address, and it is another one. This is what it says that it is.
    OtherChip { id: u16 },
    /// It did not finish in several times what its datasheet says.
    TooSlow,
    /// The chip is there, and the thermocouple has a problem.
    Thermocouple(ThermocoupleFault),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermocoupleFault {
    /// It is broken, or not connected.
    Open,
    ShortToGround,
    ShortToSupply,
}

/// A sensor in its place, and how far it got.
///
/// A measurement can be dropped at any point: the next [`Sensor::measure`] begins again. Between two of them the sensor
/// keeps what the chip said about itself as it was started. A chip that is taken away gives a trouble, and is started
/// again when it is back.
#[derive(Clone, Debug)]
pub struct Sensor {
    wiring: Wiring,
    chip: Chip,
    is_started: bool,
    /// The step whose reply comes next.
    asked: Option<Step>,
    measured_at: Option<u32>,
}

#[derive(Clone, Debug)]
enum Chip {
    Dht(Dht),
    Am2320(Am2320),
    Aht(Aht),
    Dallas(Dallas),
    Htu21(Htu21),
    Sht30(Sht30),
    Lm75(Lm75),
    Hdc1080(Hdc1080),
    Bmp180(Bmp180),
    Bmx280(Bmx280),
    Bme680(Bme680),
    Thermocouple(Thermocouple),
    Scd30(Scd30),
    Scd40(Scd40),
}

impl Chip {
    fn new(kind: Kind, place: Place) -> Self {
        match (kind, place) {
            (_, Place::OneWire { address, .. }) => Self::Dallas(Dallas::new(address)),
            // `Wiring` has no such sensor.
            (Kind::Dallas, _) => Self::Dallas(Dallas::new(crate::Address::NONE)),
            (Kind::Dht11 | Kind::Dht12, _) => Self::Dht(Dht::Tenths),
            (Kind::Dht21 | Kind::Dht22 | Kind::Am2320, _) => Self::Dht(Dht::Words),
            (Kind::Am2320I2c, _) => Self::Am2320(Am2320::default()),
            (Kind::Dht20, _) => Self::Aht(Aht::new(true)),
            (Kind::Aht10, _) => Self::Aht(Aht::new(false)),
            (Kind::Htu21, _) => Self::Htu21(Htu21::default()),
            (Kind::Sht30, _) => Self::Sht30(Sht30::new(false)),
            (Kind::Gxht30, _) => Self::Sht30(Sht30::new(true)),
            (Kind::Lm75, _) => Self::Lm75(Lm75::default()),
            (Kind::Hdc1080, _) => Self::Hdc1080(Hdc1080::default()),
            (Kind::Bmp180, _) => Self::Bmp180(Bmp180::default()),
            (Kind::Bmp280, _) => Self::Bmx280(Bmx280::new(false)),
            (Kind::Bme280, _) => Self::Bmx280(Bmx280::new(true)),
            (Kind::Bme680, _) => Self::Bme680(Bme680::default()),
            (Kind::Max31855, _) => Self::Thermocouple(Thermocouple::Max31855),
            (Kind::Max6675, _) => Self::Thermocouple(Thermocouple::Max6675),
            (Kind::Scd30, _) => Self::Scd30(Scd30::default()),
            (Kind::Scd40, _) => Self::Scd40(Scd40::default()),
        }
    }

    fn machine(&mut self) -> &mut dyn Machine {
        match self {
            Self::Dht(chip) => chip,
            Self::Am2320(chip) => chip,
            Self::Aht(chip) => chip,
            Self::Dallas(chip) => chip,
            Self::Htu21(chip) => chip,
            Self::Sht30(chip) => chip,
            Self::Lm75(chip) => chip,
            Self::Hdc1080(chip) => chip,
            Self::Bmp180(chip) => chip,
            Self::Bmx280(chip) => chip,
            Self::Bme680(chip) => chip,
            Self::Thermocouple(chip) => chip,
            Self::Scd30(chip) => chip,
            Self::Scd40(chip) => chip,
        }
    }
}

impl Sensor {
    pub fn new(wiring: Wiring) -> Self {
        let chip = Chip::new(wiring.kind(), wiring.place());
        Self { wiring, chip, is_started: false, asked: None, measured_at: None }
    }

    pub const fn wiring(&self) -> Wiring {
        self.wiring
    }

    /// How many milliseconds from now it may be asked again. `now` counts them and may go round.
    pub fn rest_ms(&self, now: u32) -> u32 {
        self.measured_at.map_or(0, |at| self.wiring.kind().interval_ms().saturating_sub(now.wrapping_sub(at)))
    }

    /// Begins to measure. The first time, and after a trouble, the chip is started before that.
    pub fn measure(&mut self, now: u32) -> Next {
        self.measured_at = Some(now);
        let next = self.chip.machine().measure(self.is_started);
        self.after(next)
    }

    /// As [`Sensor::measure`], right after another sensor on the same 1-Wire bus gave its reading. They all measured
    /// together, so this one only has to say what it found, and four of them do not take four times as long.
    pub fn measure_with_last(&mut self, now: u32) -> Next {
        if let (Chip::Dallas(chip), true) = (&mut self.chip, self.is_started) {
            self.measured_at = Some(now);
            let next = chip.read();
            return self.after(next);
        }
        self.measure(now)
    }

    /// How the last [`Step`] went. When none is waited for, there is no reading either.
    pub fn reply(&mut self, reply: Reply<'_>) -> Next {
        let chip = self.chip.machine();
        let next = match (self.asked.take(), reply) {
            (None, _) => Next::Trouble(Trouble::NoAnswer),
            (Some(Step::Listen { .. }), Reply::Pulses(pulses)) => match pulses_to_bytes(pulses) {
                Ok(bytes) => chip.reply(&bytes),
                Err(trouble) => Next::Trouble(trouble),
            },
            (Some(Step::Wait { .. }), _) => chip.reply(&[]),
            (Some(Step::I2c { read, .. } | Step::Spi { read } | Step::OneWire { read, .. }), Reply::Bytes(bytes))
                if bytes.len() == usize::from(read) =>
            {
                chip.reply(bytes)
            }
            (Some(_), _) => chip.refused(),
        };
        self.after(next)
    }

    fn after(&mut self, next: Next) -> Next {
        self.asked = None;
        match next {
            Next::Do(step) => self.asked = Some(step),
            Next::Reading(_) | Next::Same => self.is_started = true,
            Next::Trouble(_) => self.is_started = false,
        }
        next
    }

    /// What puts the chip to sleep when nobody wants to measure any more, if it works by itself. How it goes does not
    /// matter. The next measurement starts it again.
    pub fn stop(&mut self) -> Option<Step> {
        self.asked = None;
        self.is_started = false;
        self.measured_at.take().and(self.chip.machine().stop())
    }
}
