// SPDX-License-Identifier: GPL-3.0-only

//! The sensors that send a bit as two halves, one high and one low (Manchester).

use oxiflipper_signal::{Level, Manchester, Width};

use crate::check::digest;
use crate::pairs::Window;
use crate::reading::Model;
use crate::{More, Reading, Sensor};

/// How long half a bit and a whole one last.
#[derive(Clone, Copy, Debug)]
struct Widths {
    half: Window,
    whole: Window,
}

impl Widths {
    const fn of(self, length: u16) -> Option<Width> {
        if self.half.has(length) {
            Some(Width::Half)
        } else if self.whole.has(length) {
            Some(Width::Whole)
        } else {
            None
        }
    }
}

/// Finds its step in a signal that is joined at any place.
#[derive(Clone, Copy, Debug)]
struct Halves {
    manchester: Manchester,
    /// A high pulse came since it was out of step.
    is_started: bool,
}

impl Halves {
    const START: Self = Self { manchester: Manchester::INSIDE_BIT, is_started: false };

    /// The level of the first half of a bit, when one is over.
    fn hear(&mut self, level: Level, width: Width) -> Option<Level> {
        self.is_started |= level == Level::High;
        if !self.is_started {
            return None;
        }
        self.manchester.feed(level, width).unwrap_or_else(|_| {
            *self = Self::START;
            None
        })
    }
}

/// Oregon Scientific, version 2.1 and 3.0. They have the same digits, each with its lowest bit first, and version 2.1
/// sends every bit twice, first turned around.
#[derive(Clone, Copy, Debug)]
pub struct Oregon {
    version: Version,
    halves: Halves,
    /// What came first of a bit that is sent twice.
    turned: Option<bool>,
    bits: u64,
    count: u8,
    step: Step,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Version {
    Two,
    Three,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Preamble,
    /// What all models say.
    Common,
    /// What this one says after that.
    More {
        common: u64,
        model: Model,
    },
}

impl Version {
    const fn sensor(self) -> Sensor {
        match self {
            Self::Two => Sensor::Oregon2,
            Self::Three => Sensor::Oregon3,
        }
    }

    const fn widths(self) -> Widths {
        match self {
            Self::Two => Widths { half: Window::near(500, 200), whole: Window::near(1000, 200) },
            Self::Three => Widths { half: Window::near(500, 300), whole: Window::near(1100, 300) },
        }
    }

    /// Ones, and then the digit that starts the message. With how many bits of that have to be there.
    const fn preamble(self) -> (u64, u8) {
        match self {
            Self::Two => (0x7_FFF5, 19),
            Self::Three => (0xFFF_FFF5, 28),
        }
    }
}

const SUM_BITS: u8 = 8;

impl Oregon {
    pub const fn new(version: Version) -> Self {
        Self { version, halves: Halves::START, turned: None, bits: 0, count: 0, step: Step::Preamble }
    }

    pub fn hear(&mut self, level: Level, length: u16) -> Option<Reading> {
        let Some(width) = self.version.widths().of(length) else {
            *self = Self::new(self.version);
            return None;
        };
        // The first half of a 1 is high.
        let bit = self.halves.hear(!level, width)? == Level::Low;
        let bit = match (self.version, self.turned.take()) {
            (Version::Three, _) => bit,
            (Version::Two, None) => {
                self.turned = Some(bit);
                return None;
            }
            (Version::Two, Some(turned)) if turned == bit => {
                *self = Self::new(self.version);
                return None;
            }
            (Version::Two, Some(_)) => bit,
        };
        self.bits = self.bits << 1 | u64::from(bit);
        self.count = self.count.saturating_add(1);
        self.step()
    }

    fn step(&mut self) -> Option<Reading> {
        let sensor = self.version.sensor();
        let (step, found) = match self.step {
            Step::Preamble => {
                let (preamble, count) = self.version.preamble();
                if self.count < count || self.bits & ((1 << count) - 1) != preamble {
                    return None;
                }
                (Step::Common, None)
            }
            Step::Common if self.count < 32 => return None,
            Step::Common => {
                let common = turned_digits(self.bits);
                match (Model::of(sensor, (common >> 16) as u16), self.version) {
                    (Some(model), _) => (Step::More { common, model }, None),
                    // Who it is and its battery are worth a line also when the rest cannot be read.
                    (None, Version::Two) => (Step::Preamble, Some(Reading::of(sensor, 32, common, None))),
                    // Nothing says that this one is whole.
                    (None, Version::Three) => (Step::Preamble, None),
                }
            }
            Step::More { model, .. } if self.count < model.bits() + SUM_BITS => return None,
            Step::More { common, model } => {
                let more = More { bits: model.bits(), data: turned_digits(self.bits) };
                let reading = Reading::of(sensor, 32, common, Some(more));
                (Step::Preamble, Some(reading).filter(|reading| reading.checksum() != Some(false)))
            }
        };
        self.step = step;
        self.bits = 0;
        self.count = 0;
        found
    }
}

/// Turns the bits of every digit around, and leaves the digits where they are.
const fn turned_digits(number: u64) -> u64 {
    let pairs = (number & 0x5555_5555_5555_5555) << 1 | number >> 1 & 0x5555_5555_5555_5555;
    (pairs & 0x3333_3333_3333_3333) << 2 | pairs >> 2 & 0x3333_3333_3333_3333
}

/// Oregon Scientific, version 1.
#[derive(Clone, Copy, Debug)]
pub struct OregonV1 {
    high: u16,
    step: V1Step,
}

#[derive(Clone, Copy, Debug)]
enum V1Step {
    /// After so many pairs of the preamble.
    Preamble(u8),
    /// The long low pulse after the preamble was there, and a long high one comes.
    Sync,
    Bits {
        halves: Halves,
        bits: u32,
        count: u8,
        /// The first bit cannot be seen. When it is a 1, all the others are heard the wrong way around.
        is_turned: bool,
    },
}

const V1_HALF: Window = Window::near(1465, 350);
const V1_WIDTHS: Widths = Widths { half: V1_HALF, whole: Window::near(2930, 350) };
/// Four halves.
const V1_LONG: u16 = 5860;

impl OregonV1 {
    pub const START: Self = Self { high: 0, step: V1Step::Preamble(0) };

    pub fn hear(&mut self, level: Level, length: u16) -> Option<Reading> {
        if let V1Step::Bits { halves, bits, count, is_turned } = &mut self.step {
            if let Some(width) = V1_WIDTHS.of(length) {
                if let Some(first) = halves.hear(level, width) {
                    *bits = *bits << 1 | u32::from(first == Level::High);
                    *count = count.saturating_add(1);
                }
                return None;
            }
            let data = if *is_turned { !*bits | 1 << 31 } else { *bits };
            let is_whole = level == Level::Low && length >= V1_LONG && *count == 32;
            *self = Self::START;
            return (is_whole && v1_is_right(data)).then(|| Reading::of(Sensor::OregonV1, 32, data.into(), None));
        }
        if level == Level::High {
            self.high = length;
            return None;
        }
        let is_half = V1_HALF.has(self.high);
        self.step = match self.step {
            V1Step::Preamble(count) if is_half && V1_HALF.has(length) => V1Step::Preamble(count.saturating_add(1)),
            V1Step::Preamble(8..) if is_half && Window::near(3 * 1465, 350).has(length) => V1Step::Sync,
            V1Step::Sync if Window::near(V1_LONG, 350).has(self.high) => {
                V1Step::Bits { halves: Halves::START, bits: 0, count: 1, is_turned: length < V1_LONG }
            }
            _ => V1Step::Preamble(0),
        };
        None
    }
}

fn v1_is_right(data: u32) -> bool {
    let [sent, bytes @ ..] = data.reverse_bits().to_be_bytes();
    let sum: u32 = bytes.into_iter().map(u32::from).sum();
    // What does not fit is added again.
    data != 0 && (sum + (sum >> 8)) as u8 == sent
}

/// Ambient Weather F007TH and the like.
#[derive(Clone, Copy, Debug)]
pub struct Ambient {
    halves: Halves,
    /// The last bits, with the end of the preamble.
    bits: u64,
}

const AMBIENT_WIDTHS: Widths = Widths { half: Window::near(500, 120), whole: Window::near(1000, 240) };
/// The preamble and the kind of sensor, which come before the 40 bits with the values and the 8 of the sum. The first
/// bits of the preamble may be lost.
const AMBIENT_HEADERS: [u64; 2] = [0x0FFD_4400_0000_0000, 0x0001_4400_0000_0000];
const AMBIENT_MASK: u64 = 0x0FFF_FC00_0000_0000;

impl Ambient {
    pub const START: Self = Self { halves: Halves::START, bits: 0 };

    pub fn hear(&mut self, level: Level, length: u16) -> Option<Reading> {
        let Some(width) = AMBIENT_WIDTHS.of(length) else {
            *self = Self::START;
            return None;
        };
        let first = self.halves.hear(level, width)?;
        self.bits = self.bits << 1 | u64::from(first == Level::High);
        let [.., b0, b1, b2, b3, b4, sum] = self.bits.to_be_bytes();
        let is_whole = AMBIENT_HEADERS.contains(&(self.bits & AMBIENT_MASK))
            && digest(&[b0, b1, b2, b3, b4], 0x98, 0x3E) ^ 0x64 == sum;
        is_whole.then(|| Reading::of(Sensor::AmbientWeather, 48, self.bits, None))
    }
}
