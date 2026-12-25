// SPDX-License-Identifier: GPL-3.0-only

//! The AS7331, which measures the three bands of ultraviolet, and how long a person can stay in that light.
//!
//! The registers, the full scales and the limits of exposure are read in the UV Meter of Momentum, by Michael Baisch,
//! which takes them from the datasheet of ams OSRAM (DS001047) and from the threshold limits of the ACGIH.

use core::ops::Div;

use crate::bus::whole;
use crate::{Chip, Failed, Step};

/// What its two address pins can give.
pub const ADDRESSES: [u8; 4] = [0x74, 0x75, 0x76, 0x77];

const LOOK_AGAIN: u32 = 200_000;
/// It wakes up in 1.2 ms, and in 2 ms at the most.
const WAKE: u32 = 2_000;

/// One value for each band.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bands<T> {
    /// 315 to 410 nm.
    pub a: T,
    /// 280 to 315 nm.
    pub b: T,
    /// 240 to 280 nm.
    pub c: T,
}

/// How much the light is amplified: a power of two, up to 2048.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Gain(u8);

/// How long the light is gathered: a power of two of milliseconds, up to 16384.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Time(u8);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reading {
    pub raw: Bands<u16>,
    /// Of the chip, in degrees Celsius.
    pub temperature: f32,
    pub gain: Gain,
    pub time: Time,
    /// Something inside of the chip was full, so there is more light than the numbers say.
    pub is_over: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fact {
    Reading(Reading),
    Missing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    /// uW/cm2
    MicrowattPerSquareCentimeter,
    /// W/m2
    WattPerSquareMeter,
    /// mW/m2
    MilliwattPerSquareMeter,
}

pub struct As7331 {
    /// None looks for it at every address.
    address: Option<u8>,
    looking_at: usize,
    gain: Gain,
    time: Time,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    Find,
    Wake,
    Identity,
    /// The registers of [`As7331::setup`], one after the other. All of them go before each measurement, so that a chip
    /// that lost its power for a moment does not measure in another way than the numbers are read.
    Setup(usize),
    Measure,
    Status,
    Temperature {
        is_over: bool,
    },
    Results {
        is_over: bool,
        temperature: f32,
    },
    Again,
}

/// Awake, with its settings open.
const OPEN: u8 = 0x02;
/// Awake, measuring once.
const START: u8 = 0x83;
const ASLEEP: u8 = 0x42;

const NOT_READY: u16 = 1 << 10;
/// Of the converter, of a result, and of the count of time.
const OVER: u16 = 1 << 13 | 1 << 14 | 1 << 15;

impl Gain {
    /// 2.
    pub const USUAL: Self = Self(1);

    /// The amplification itself.
    pub const fn factor(self) -> u16 {
        1 << self.0
    }

    pub const fn up(self) -> Option<Self> {
        if self.0 < 11 { Some(Self(self.0 + 1)) } else { None }
    }

    pub const fn down(self) -> Option<Self> {
        if self.0 > 0 { Some(Self(self.0 - 1)) } else { None }
    }

    /// The chip counts from the highest.
    const fn code(self) -> u8 {
        11 - self.0
    }
}

impl Time {
    /// 64 ms.
    pub const USUAL: Self = Self(6);

    pub const fn milliseconds(self) -> u32 {
        1 << self.0
    }

    pub const fn up(self) -> Option<Self> {
        if self.0 < 14 { Some(Self(self.0 + 1)) } else { None }
    }

    pub const fn down(self) -> Option<Self> {
        if self.0 > 0 { Some(Self(self.0 - 1)) } else { None }
    }
}

impl<T> Bands<T> {
    pub fn map<U>(self, each: impl Fn(T) -> U) -> Bands<U> {
        Bands { a: each(self.a), b: each(self.b), c: each(self.c) }
    }
}

impl Bands<f32> {
    fn sum(self) -> f32 {
        self.a + self.b + self.c
    }

    fn times(self, other: Self) -> Self {
        Self { a: self.a * other.a, b: self.b * other.b, c: self.c * other.c }
    }
}

impl Div<f32> for Bands<f32> {
    type Output = Self;

    fn div(self, by: f32) -> Self {
        self.map(|band| band / by)
    }
}

impl Reading {
    /// The light on each square centimeter, in microwatts.
    pub fn irradiance(&self) -> Bands<f32> {
        /// What the highest count stands for with an amplification of 1, at the usual clock of 1.024 MHz.
        const FULL: Bands<f32> = Bands { a: 348_160.0, b: 387_072.0, c: 169_984.0 };
        // 1024 counts in each millisecond.
        let counts = self.time.milliseconds() as f32 * 1024.0;
        self.raw.map(f32::from).times(FULL) / f32::from(self.gain.factor()) / counts
    }

    /// The bands with so little light that it is mostly noise, or so much that the count is full.
    pub fn is_poor(&self) -> Bands<bool> {
        self.raw.map(|raw| raw < 5 || raw == u16::MAX)
    }
}

/// How much harm the light does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Exposure {
    /// The part of the harm that each band does, all of them 1 together.
    pub share: Bands<f32>,
    /// How long a person can stay in it in one day, in seconds.
    pub longest: f32,
}

impl Exposure {
    /// None when there is no ultraviolet at all. With the eyes protected, only the skin counts.
    pub fn of(irradiance: Bands<f32>, eyes_are_protected: bool) -> Option<Self> {
        /// In a day, in microjoules on each square centimeter: 3 mJ.
        const DOSE: f32 = 3000.0;
        let weight = if eyes_are_protected {
            Bands { a: 0.000_282_4, b: 0.2009, c: 0.2547 }
        } else {
            Bands { a: 0.000_282_4, b: 0.3814, c: 0.6047 }
        };
        let harm = irradiance.times(weight);
        let sum = harm.sum();
        (sum > 0.0).then(|| Self { share: harm / sum, longest: DOSE / sum })
    }
}

impl Unit {
    pub const ALL: [Self; 3] =
        [Self::MicrowattPerSquareCentimeter, Self::WattPerSquareMeter, Self::MilliwattPerSquareMeter];

    /// From the unit of [`Reading::irradiance`].
    pub fn from_microwatts(self, irradiance: f32) -> f32 {
        match self {
            Self::MicrowattPerSquareCentimeter => irradiance,
            Self::WattPerSquareMeter => irradiance * 0.01,
            Self::MilliwattPerSquareMeter => irradiance * 10.0,
        }
    }
}

impl As7331 {
    /// Without an address, the chip is looked for at each one.
    pub const fn new(address: Option<u8>, gain: Gain, time: Time) -> Self {
        Self { address, looking_at: 0, gain, time, at: At::Find }
    }

    /// Measures in this way from now on. What was being measured is dropped.
    pub fn set(&mut self, gain: Gain, time: Time) {
        (self.gain, self.time) = (gain, time);
        self.at = At::Find;
    }

    const fn setup(&self) -> [[u8; 2]; 5] {
        [
            [0x00, OPEN],
            [0x06, self.gain.code() << 4 | self.time.0],
            // The temperature is measured too, and no divider is used.
            [0x07, 0x40],
            // One measurement each time it is told to, with the clock of 1.024 MHz.
            [0x08, 0x40],
            [0x00, START],
        ]
    }

    fn lose(&mut self) -> Option<Fact> {
        self.looking_at += 1;
        if self.address.is_none() && self.looking_at < ADDRESSES.len() {
            self.at = At::Find;
            return None;
        }
        self.looking_at = 0;
        self.at = At::Again;
        Some(Fact::Missing)
    }
}

impl Chip for As7331 {
    type Fact = Fact;

    fn address(&self) -> Option<u8> {
        Some(self.address.unwrap_or(ADDRESSES[self.looking_at]))
    }

    fn step(&self) -> Step {
        match self.at {
            At::Find => Step::write([0x00, OPEN]),
            At::Wake => Step::Wait(WAKE),
            At::Identity => Step::ask(0x02, 1),
            At::Setup(which) => Step::write(self.setup()[which]),
            At::Measure => Step::Wait(self.time.milliseconds() * 1000 + 1000),
            At::Status => Step::ask(0x00, 2),
            At::Temperature { .. } => Step::ask(0x01, 2),
            At::Results { .. } => Step::ask(0x02, 6),
            At::Again => Step::Wait(LOOK_AGAIN),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Fact> {
        if answer.is_err() {
            return self.lose();
        }
        let word = whole(answer).map(u16::from_le_bytes).unwrap_or_default();
        self.at = match self.at {
            At::Again => At::Find,
            At::Find => At::Wake,
            At::Wake => At::Identity,
            // Its part number and its revision.
            At::Identity if whole(answer) == Some([0x21]) => At::Setup(0),
            At::Identity => return self.lose(),
            At::Setup(which) if which + 1 < self.setup().len() => At::Setup(which + 1),
            At::Setup(_) => At::Measure,
            At::Measure => At::Status,
            At::Status if word & NOT_READY != 0 => At::Status,
            At::Status => At::Temperature { is_over: word & OVER != 0 },
            At::Temperature { is_over } => At::Results { is_over, temperature: f32::from(word & 0x0FFF) * 0.05 - 66.9 },
            At::Results { is_over, temperature } => {
                let Some([a, a_high, b, b_high, c, c_high]) = whole(answer) else { return self.lose() };
                self.at = At::Setup(0);
                let raw = Bands {
                    a: u16::from_le_bytes([a, a_high]),
                    b: u16::from_le_bytes([b, b_high]),
                    c: u16::from_le_bytes([c, c_high]),
                };
                return Some(Fact::Reading(Reading { raw, temperature, gain: self.gain, time: self.time, is_over }));
            }
        };
        None
    }

    fn off(&self) -> Option<Step> {
        Some(Step::write([0x00, ASLEEP]))
    }
}
