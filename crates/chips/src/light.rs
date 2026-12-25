// SPDX-License-Identifier: GPL-3.0-only

//! The BH1750 and the MAX44009, which measure how light a place is, and what a photographer makes of that.
//!
//! The commands of the BH1750 are from its datasheet (ROHM, technical note 11046EDT01). The registers of the MAX44009
//! are read in the Lightmeter of Momentum, by Oleksii Kutuzov, as its datasheet could not be read. The settings and the
//! lists of the camera are those of that app.

mod exposure;
mod settings;

use crate::bus::whole;
use crate::{Chip, Failed, Step};

pub use exposure::{APERTURES, Index, Light, Near, SPEEDS, Speed, nearest};
pub use settings::{FILTERS, ISOS, Settings};

/// How often there is a reading.
const EVERY: u32 = 200_000;

/// How much light the white dome over the sensor takes away.
const DOME: f32 = 2.3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    Bh1750,
    Max44009,
}

/// The two addresses that a pin of the sensor chooses from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pin {
    Low,
    High,
}

/// How fine a step of the BH1750 is: 4 lx, 1 lx or 0.5 lx. The MAX44009 finds its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Resolution {
    Low,
    High,
    Highest,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fact {
    Lux(f32),
    /// There is more light than the sensor can tell.
    TooBright,
    Missing,
}

pub struct Meter {
    model: Model,
    address: u8,
    resolution: Resolution,
    has_dome: bool,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// The commands that start the BH1750, one after the other.
    Start(usize),
    Measure,
    Convert,
    Take,
    Mode,
    High,
    Low {
        high: u8,
    },
    /// The first half once more: when it changed, the second was of another reading.
    Check {
        high: u8,
        low: u8,
    },
    Rest(u32),
    Again,
}

/// Power on, forget the last reading, and the usual time to gather light, which goes in two halves.
const BH1750_START: [u8; 4] = [0x01, 0x07, 0x40 | USUAL_TIME >> 5, 0x60 | USUAL_TIME & 0x1F];
const USUAL_TIME: u8 = 69;

impl Model {
    pub const ALL: [Self; 2] = [Self::Bh1750, Self::Max44009];

    pub const fn address(self, pin: Pin) -> u8 {
        match (self, pin) {
            (Self::Bh1750, Pin::Low) => 0x23,
            (Self::Bh1750, Pin::High) => 0x5C,
            (Self::Max44009, Pin::Low) => 0x4A,
            (Self::Max44009, Pin::High) => 0x4B,
        }
    }

    const fn start(self) -> At {
        match self {
            Self::Bh1750 => At::Start(0),
            Self::Max44009 => At::Mode,
        }
    }
}

impl Pin {
    pub const ALL: [Self; 2] = [Self::Low, Self::High];
}

impl Resolution {
    pub const ALL: [Self; 3] = [Self::Low, Self::High, Self::Highest];

    /// One measurement, after which the sensor sleeps.
    const fn command(self) -> u8 {
        match self {
            Self::Low => 0x23,
            Self::High => 0x20,
            Self::Highest => 0x21,
        }
    }

    /// The longest that a measurement takes, by the datasheet.
    const fn time(self) -> u32 {
        match self {
            Self::Low => 24_000,
            Self::High | Self::Highest => 180_000,
        }
    }

    fn lux(self, raw: u16) -> f32 {
        let lux = f32::from(raw) / 1.2;
        if self == Self::Highest { lux / 2.0 } else { lux }
    }
}

/// What the two registers of the MAX44009 say: four bits of an exponent and eight of a number. None is its overrange.
fn max44009_lux(high: u8, low: u8) -> Option<f32> {
    let exponent = high >> 4;
    let number = u32::from(high << 4 | low & 0x0F) << exponent;
    (exponent < 0x0F).then_some(number as f32 * 0.045)
}

impl Meter {
    pub const fn new(settings: &Settings) -> Self {
        Self {
            model: settings.model,
            address: settings.model.address(settings.pin),
            resolution: settings.resolution,
            has_dome: settings.has_dome,
            at: settings.model.start(),
        }
    }

    fn lux(&self, lux: f32) -> Option<Fact> {
        Some(Fact::Lux(if self.has_dome { lux * DOME } else { lux }))
    }
}

impl Chip for Meter {
    type Fact = Fact;

    fn address(&self) -> Option<u8> {
        Some(self.address)
    }

    fn step(&self) -> Step {
        match self.at {
            At::Start(which) => Step::write([BH1750_START[which]]),
            At::Measure => Step::write([self.resolution.command()]),
            At::Convert => Step::Wait(self.resolution.time()),
            At::Take => Step::Read(2),
            // Measures all the time, by itself.
            At::Mode => Step::write([0x02, 0x80]),
            At::High | At::Check { .. } => Step::ask(0x03, 1),
            At::Low { .. } => Step::ask(0x04, 1),
            At::Rest(time) => Step::Wait(time),
            At::Again => Step::Wait(EVERY),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Fact> {
        let Ok(bytes) = answer else {
            self.at = At::Again;
            return Some(Fact::Missing);
        };
        let byte = bytes.first().copied().unwrap_or_default();
        self.at = match self.at {
            At::Start(which) if which + 1 < BH1750_START.len() => At::Start(which + 1),
            At::Start(_) => At::Measure,
            At::Measure => At::Convert,
            At::Convert => At::Take,
            At::Mode => At::High,
            At::High => At::Low { high: byte },
            At::Low { high } => At::Check { high, low: byte },
            At::Check { high, .. } if high != byte => At::Low { high: byte },
            At::Rest(_) if self.model == Model::Bh1750 => At::Measure,
            At::Rest(_) => At::High,
            At::Again => self.model.start(),
            At::Take => {
                self.at = At::Rest(EVERY - self.resolution.time());
                return match whole(answer).map(u16::from_be_bytes) {
                    None => Some(Fact::Missing),
                    Some(u16::MAX) => Some(Fact::TooBright),
                    Some(raw) => self.lux(self.resolution.lux(raw)),
                };
            }
            At::Check { high, low } => {
                self.at = At::Rest(EVERY);
                return max44009_lux(high, low).map_or(Some(Fact::TooBright), |lux| self.lux(lux));
            }
        };
        None
    }

    fn off(&self) -> Option<Step> {
        match self.model {
            Model::Bh1750 => Some(Step::write([0x00])),
            // Between two measurements it uses less than a microampere.
            Model::Max44009 => None,
        }
    }
}

/// How many readings are remembered.
pub const REMEMBERED: usize = 40;

/// The light of a while: now, the most there was, and the last readings.
#[derive(Clone, Debug)]
pub struct Record {
    peak: f32,
    last: [f32; REMEMBERED],
    next: usize,
}

impl Record {
    pub const fn new() -> Self {
        Self { peak: 0.0, last: [0.0; REMEMBERED], next: 0 }
    }

    pub fn add(&mut self, lux: f32) {
        self.peak = self.peak.max(lux);
        self.last[self.next] = lux;
        self.next = (self.next + 1) % REMEMBERED;
    }

    pub const fn now(&self) -> f32 {
        self.last[(self.next + REMEMBERED - 1) % REMEMBERED]
    }

    pub const fn peak(&self) -> f32 {
        self.peak
    }

    /// The most starts again from what there is now.
    pub const fn forget_peak(&mut self) {
        self.peak = self.now();
    }

    /// The oldest first. Before there were as many readings, the first ones are zero.
    pub fn last(&self) -> impl ExactSizeIterator<Item = f32> {
        (0..REMEMBERED).map(|place| self.last[(self.next + place) % REMEMBERED])
    }
}

impl Default for Record {
    fn default() -> Self {
        Self::new()
    }
}

/// How high the bar of a reading is, where each step is 1.4 times as much light. Nothing up to 1 lx.
pub fn bar(lux: f32) -> u16 {
    if lux > 1.0 { (libm::log10f(lux) / 0.146_128_04) as u16 } else { 0 }
}
