// SPDX-License-Identifier: GPL-3.0-only

//! The LM75 and the HDC1080 of Texas Instruments. The LM75 is made by many others too.

use crate::machine::{Machine, ask, read, wait, word, write};
use crate::{Bytes, Next, Reading, Step, Trouble};

#[derive(Clone, Debug, Default)]
pub struct Lm75 {
    last: Lm75Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Lm75Step {
    #[default]
    Started,
    Measured,
    Read,
}

impl Lm75 {
    const TEMPERATURE: u8 = 0;
    const CONFIGURATION: u8 = 1;
    /// The bit of the configuration with which it sleeps. All others stay 0, as they are without power.
    const SLEEPS: u8 = 1;
}

impl Machine for Lm75 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.last = Lm75Step::Read;
            ask([Self::TEMPERATURE], 2)
        } else {
            self.last = Lm75Step::Started;
            write([Self::CONFIGURATION, 0])
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Lm75Step::Started => {
                self.last = Lm75Step::Measured;
                // As long as one measurement takes. Before that it says what it found the last time.
                wait(100)
            }
            Lm75Step::Measured => self.measure(true),
            // The first 11 bits count, in eighths of a degree. One with 9 bits has zeros or anything after them.
            Lm75Step::Read => Next::Reading(Reading::temperature(f32::from(word(bytes, 0).cast_signed() >> 5) / 8.0)),
        }
    }

    fn stop(&self) -> Option<Step> {
        Some(Step::I2c { write: Bytes::new([Self::CONFIGURATION, Self::SLEEPS]), read: 0 })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Hdc1080 {
    last: Hdc1080Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Hdc1080Step {
    #[default]
    Identified,
    Started,
    AskedTemperature,
    MeasuredTemperature,
    ReadTemperature,
    AskedHumidity {
        temperature: f32,
    },
    MeasuredHumidity {
        temperature: f32,
    },
    ReadHumidity {
        temperature: f32,
    },
}

impl Hdc1080 {
    const TEMPERATURE: u8 = 0;
    const HUMIDITY: u8 = 1;
    const CONFIGURATION: u8 = 2;
    const IDENTITY: u8 = 0xFF;
    const ID: u16 = 0x1050;
    /// How long it takes for each of the two, with 14 bits. It is 6.5 ms by its datasheet.
    const TAKES_MS: u16 = 10;
}

impl Machine for Hdc1080 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.last = Hdc1080Step::AskedTemperature;
            write([Self::TEMPERATURE])
        } else {
            self.last = Hdc1080Step::Identified;
            ask([Self::IDENTITY], 2)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        let share = |bytes: &[u8]| f32::from(word(bytes, 0)) / 65_536.0;
        match self.last {
            Hdc1080Step::Identified if word(bytes, 0) != Self::ID => {
                Next::Trouble(Trouble::OtherChip { id: word(bytes, 0) })
            }
            Hdc1080Step::Identified => {
                self.last = Hdc1080Step::Started;
                // One of the two at a time, both with 14 bits, and the heater off.
                write([Self::CONFIGURATION, 0, 0])
            }
            Hdc1080Step::Started => self.measure(true),
            Hdc1080Step::AskedTemperature => {
                self.last = Hdc1080Step::MeasuredTemperature;
                wait(Self::TAKES_MS)
            }
            Hdc1080Step::MeasuredTemperature => {
                self.last = Hdc1080Step::ReadTemperature;
                read(2)
            }
            Hdc1080Step::ReadTemperature => {
                self.last = Hdc1080Step::AskedHumidity { temperature: share(bytes) * 165.0 - 40.0 };
                write([Self::HUMIDITY])
            }
            Hdc1080Step::AskedHumidity { temperature } => {
                self.last = Hdc1080Step::MeasuredHumidity { temperature };
                wait(Self::TAKES_MS)
            }
            Hdc1080Step::MeasuredHumidity { temperature } => {
                self.last = Hdc1080Step::ReadHumidity { temperature };
                read(2)
            }
            Hdc1080Step::ReadHumidity { temperature } => {
                Next::Reading(Reading::with_humidity(temperature, share(bytes) * 100.0))
            }
        }
    }
}
