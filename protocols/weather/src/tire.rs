// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Carrier, Decoder, Level, Manchester, Pulse, Width};
use oxiflipper_stays::Stays;

use crate::check::crc8;
use crate::{Pressure, Temperature};

/// The kinds of tire sensors.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum TireSensor {
    /// Schrader 3013 and 3015 (MRX-GG4), as in cars of KIA and Mercedes-Benz.
    SchraderGg4,
}

/// What a tire sensor said once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Tire {
    pub sensor: TireSensor,
    /// The message, the first bit highest.
    pub data: u64,
}

/// The field that makes a sensor send while the car stands still, held next to the valve. It carries nothing.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Wake {
    /// Works on most sensors.
    #[default]
    Common,
}

impl TireSensor {
    pub const ALL: [Self; 1] = [Self::SchraderGg4];

    /// The name it has in files and on the screen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SchraderGg4 => "Schrader GG4",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sensor| sensor.name() == name)
    }

    /// How many bits a message has.
    pub const fn bits(self) -> u8 {
        match self {
            Self::SchraderGg4 => 64,
        }
    }
}

impl Tire {
    /// It has 28 bits. Upstream takes four flags before it for a part of it, so there one tire has many numbers.
    pub const fn id(&self) -> u32 {
        (self.data >> 24) as u32 & 0x0FFF_FFFF
    }

    /// What the sensor says about itself. It changes with the pressure, and nobody has published what each bit is. If one
    /// of them is for a low battery, nobody can tell which.
    pub const fn flags(&self) -> u8 {
        (self.data >> 52) as u8
    }

    /// A step is 25 mbar. From rtl_433, and it fits the range of 350 kPa in the papers of the FCC. Upstream takes it for
    /// 2.5 psi, and so shows 6.9 times too much.
    pub const fn pressure(&self) -> Pressure {
        Pressure::from_pascals((self.data >> 16 & 0xFF) as u32 * 2500)
    }

    pub const fn temperature(&self) -> Temperature {
        Temperature::from_celsius(((self.data >> 8 & 0xFF) as i16 - 50) * 10)
    }
}

impl Wake {
    /// In milliseconds. It stops by itself after this long.
    pub const LONGEST: u32 = 3000;

    pub const fn carrier(self) -> Carrier {
        match self {
            Self::Common => Carrier { frequency: 125_000, duty: 500_000 },
        }
    }
}

/// Hears tire sensors.
#[derive(Clone, Copy, Debug)]
pub struct TireReceiver {
    message: Option<Message>,
}

/// What came after the long pulse that starts a message.
#[derive(Clone, Copy, Debug)]
struct Message {
    manchester: Manchester,
    bits: u64,
    count: u8,
}

/// In microseconds, from the app TPMS Reader.
const START: u32 = 480;
const HALF: u32 = 120;
const WHOLE: u32 = 240;
const TOLERANCE: u32 = 55;
/// Zeros that come before the message.
const ZEROS: u8 = 3;
/// A message starts with these four bits, which its checksum takes for zeros. From rtl_433. Upstream leaves the whole
/// first byte out of the sum, so it loses the messages with a flag there, and hears one where there are only zeros.
const PREAMBLE: u16 = 0x30;

impl TireReceiver {
    pub const fn new() -> Self {
        Self { message: None }
    }
}

impl Default for TireReceiver {
    fn default() -> Self {
        Self::new()
    }
}

impl Message {
    const EMPTY: Self = Self { manchester: Manchester::BETWEEN_BITS, bits: 0, count: 0 };

    /// None if the pulse is not a part of it.
    fn with(mut self, pulse: Pulse) -> Option<Self> {
        let width = if pulse.is_near(WHOLE, TOLERANCE) {
            Width::Whole
        } else if pulse.is_near(HALF, TOLERANCE) {
            Width::Half
        } else {
            return None;
        };
        if let Some(first) = self.manchester.feed(pulse.level(), width).ok()? {
            self.bits = self.bits << 1 | u64::from(first == Level::High);
            self.count += 1;
        }
        (self.count != ZEROS || self.bits == 0).then_some(self)
    }
}

impl Decoder for TireReceiver {
    type Found = Tire;

    fn feed(&mut self, pulse: Pulse) -> Option<Tire> {
        self.message = self.message.and_then(|message| message.with(pulse));
        match self.message {
            None if pulse.level() == Level::High && pulse.is_near(START, TOLERANCE) => {
                self.message = Some(Message::EMPTY);
                None
            }
            Some(Message { bits, count, .. }) if count == ZEROS + 64 => {
                self.message = None;
                let [message @ .., sum] = bits.to_be_bytes();
                (crc8(&message, 0x07, PREAMBLE) == sum).then_some(Tire { sensor: TireSensor::SchraderGg4, data: bits })
            }
            _ => None,
        }
    }

    /// The first half of the last bit ends a message, so none is over only now.
    fn silence(&mut self) -> Option<Tire> {
        self.reset();
        None
    }

    fn reset(&mut self) {
        self.message = None;
    }
}
