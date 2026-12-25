// SPDX-License-Identifier: GPL-3.0-only

//! The sensors of Sensirion, and those of others that are asked as they are: the HTU21, the SHT30 and its copy, and the
//! SCD30 and the SCD40 for CO2.

use crate::checksum::crc8;
use crate::machine::{Machine, read, wait, word, write};
use crate::{Bytes, Next, Reading, Step, Trouble};

/// Numbers of 16 bits, each with its checksum. None when one of them does not fit.
fn words<const N: usize>(bytes: &[u8]) -> Option<[u16; N]> {
    let mut words = [0; N];
    for (found, bytes) in words.iter_mut().zip(bytes.as_chunks::<3>().0) {
        if crc8(&bytes[..2], 0xFF) != bytes[2] {
            return None;
        }
        *found = word(bytes, 0);
    }
    Some(words)
}

/// Temperature and humidity of an SHT30 and of an SCD40.
fn reading(temperature: u16, humidity: u16) -> Reading {
    let share = |number: u16| f32::from(number) / 65_535.0;
    Reading::with_humidity(share(temperature) * 175.0 - 45.0, share(humidity) * 100.0)
}

/// The HTU21, the SHT2x and the Si70xx.
#[derive(Clone, Debug, Default)]
pub struct Htu21 {
    last: Htu21Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Htu21Step {
    #[default]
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

impl Htu21 {
    /// The lowest two bits say which of the two it is. They are no part of the number.
    fn share(bytes: &[u8]) -> Option<f32> {
        (crc8(&bytes[..2], 0) == bytes[2]).then(|| f32::from(word(bytes, 0) & !0b11) / 65_536.0)
    }
}

impl Machine for Htu21 {
    /// Unitemp asks for one of the two each time, and all sensors of this kind share whose turn it is. Here each
    /// measurement has both.
    fn measure(&mut self, _: bool) -> Next {
        self.last = Htu21Step::AskedTemperature;
        write([0xF3])
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Htu21Step::AskedTemperature => {
                self.last = Htu21Step::MeasuredTemperature;
                // The slowest is the SHT21. An HTU21 takes 50 ms at most.
                wait(85)
            }
            Htu21Step::MeasuredTemperature => {
                self.last = Htu21Step::ReadTemperature;
                read(3)
            }
            Htu21Step::ReadTemperature => match Self::share(bytes) {
                Some(share) => {
                    self.last = Htu21Step::AskedHumidity { temperature: share * 175.72 - 46.85 };
                    write([0xF5])
                }
                None => Next::Trouble(Trouble::Damaged),
            },
            Htu21Step::AskedHumidity { temperature } => {
                self.last = Htu21Step::MeasuredHumidity { temperature };
                // Again the SHT21. A Si70xx measures the temperature once more and takes 23 ms.
                wait(29)
            }
            Htu21Step::MeasuredHumidity { temperature } => {
                self.last = Htu21Step::ReadHumidity { temperature };
                read(3)
            }
            Htu21Step::ReadHumidity { temperature } => match Self::share(bytes) {
                // At both ends it says a little more than there is.
                Some(share) => {
                    let humidity = (share * 125.0 - 6.0).clamp(0.0, 100.0);
                    Next::Reading(Reading::with_humidity(temperature, humidity))
                }
                None => Next::Trouble(Trouble::Damaged),
            },
        }
    }
}

/// The SHT30, SHT31 and SHT35, and their copies by GXCAS.
#[derive(Clone, Debug)]
pub struct Sht30 {
    is_copy: bool,
    last: Sht30Step,
}

#[derive(Clone, Copy, Debug)]
enum Sht30Step {
    Stopped,
    Idle,
    Started,
    Working,
    Asked,
    Measured,
    Read,
}

impl Sht30 {
    /// Stops measuring by itself. Then it hears other commands.
    const STOP: [u8; 2] = [0x30, 0x93];
    /// Measures twice in a second, by itself.
    const START: [u8; 2] = [0x22, 0x36];
    /// Gives what was measured last.
    const FETCH: [u8; 2] = [0xE0, 0x00];
    /// Measures once, as well as it can, and does not hold the clock meanwhile.
    const MEASURE: [u8; 2] = [0x24, 0x00];
    const TAKES_MS: u16 = 16;

    pub const fn new(is_copy: bool) -> Self {
        Self { is_copy, last: Sht30Step::Stopped }
    }
}

impl Machine for Sht30 {
    /// Unitemp fetches from an SHT30 too, and never starts it. By its datasheet it does not answer then, so we ask it to
    /// measure once each time. The copies measure by themselves, as there.
    fn measure(&mut self, is_started: bool) -> Next {
        if !is_started {
            self.last = Sht30Step::Stopped;
            write(Self::STOP)
        } else if self.is_copy {
            self.last = Sht30Step::Measured;
            write(Self::FETCH)
        } else {
            self.last = Sht30Step::Asked;
            write(Self::MEASURE)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Sht30Step::Stopped => {
                self.last = Sht30Step::Idle;
                wait(1)
            }
            Sht30Step::Idle if self.is_copy => {
                self.last = Sht30Step::Started;
                write(Self::START)
            }
            Sht30Step::Started => {
                self.last = Sht30Step::Working;
                wait(Self::TAKES_MS)
            }
            Sht30Step::Idle | Sht30Step::Working => self.measure(true),
            Sht30Step::Asked => {
                self.last = Sht30Step::Measured;
                wait(Self::TAKES_MS)
            }
            Sht30Step::Measured => {
                self.last = Sht30Step::Read;
                read(6)
            }
            Sht30Step::Read => match words(bytes) {
                Some([temperature, humidity]) => Next::Reading(reading(temperature, humidity)),
                None => Next::Trouble(Trouble::Damaged),
            },
        }
    }

    fn refused(&mut self) -> Next {
        match self.last {
            // One that already sleeps does not have to hear it.
            Sht30Step::Stopped => self.reply(&[]),
            _ => Next::Trouble(Trouble::NoAnswer),
        }
    }

    fn stop(&self) -> Option<Step> {
        self.is_copy.then(|| Step::I2c { write: Bytes::new(Self::STOP), read: 0 })
    }
}

/// A command of an SCD30 or an SCD40 with a number.
fn command(command: u16, number: u16) -> Next {
    let ([a, b], [high, low]) = (command.to_be_bytes(), number.to_be_bytes());
    write([a, b, high, low, crc8(&[high, low], 0xFF)])
}

/// The SCD30. It keeps what it is told also without power, so it is only told what it does not know yet.
#[derive(Clone, Debug, Default)]
pub struct Scd30 {
    last: Scd30Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Scd30Step {
    #[default]
    Started,
    Asked(Scd30Ask),
    Ready(Scd30Ask),
    Read(Scd30Ask),
    /// It was told another number.
    Told(Scd30Ask),
}

#[derive(Clone, Copy, Debug)]
enum Scd30Ask {
    /// How many seconds from one measurement to the next.
    Interval,
    /// Whether it corrects itself, from the cleanest air of each week.
    Correction,
    /// Whether there is something new.
    IsNew,
    Values,
}

impl Scd30Ask {
    const fn command(self) -> u16 {
        match self {
            Self::Interval => 0x4600,
            Self::Correction => 0x5306,
            Self::IsNew => 0x0202,
            Self::Values => 0x0300,
        }
    }

    const fn length(self) -> u8 {
        match self {
            Self::Interval | Self::Correction | Self::IsNew => 3,
            Self::Values => 18,
        }
    }
}

impl Scd30 {
    /// Measure from now on. The number is the pressure of the air in hPa, and 0 is for not knowing it.
    const START: u16 = 0x0010;
    const STOP: [u8; 2] = [0x01, 0x04];

    fn ask(&mut self, what: Scd30Ask) -> Next {
        self.last = Scd30Step::Asked(what);
        write(what.command().to_be_bytes())
    }

    fn after(&mut self, what: Scd30Ask) -> Next {
        match what {
            Scd30Ask::Interval => self.ask(Scd30Ask::Correction),
            Scd30Ask::Correction | Scd30Ask::Values => self.ask(Scd30Ask::IsNew),
            Scd30Ask::IsNew => self.ask(Scd30Ask::Values),
        }
    }

    fn setting(&mut self, what: Scd30Ask, bytes: &[u8], wanted: u16) -> Next {
        match words(bytes) {
            Some([now]) if now == wanted => self.after(what),
            Some([_]) => {
                self.last = Scd30Step::Told(what);
                command(what.command(), wanted)
            }
            None => Next::Trouble(Trouble::Damaged),
        }
    }

    /// Three floats, each in two numbers with a checksum.
    fn values(bytes: &[u8]) -> Next {
        let Some([a, b, c, d, e, f]) = words(bytes) else {
            return Next::Trouble(Trouble::Damaged);
        };
        let float = |high: u16, low: u16| f32::from_bits(u32::from(high) << 16 | u32::from(low));
        Next::Reading(Reading { co2: Some(float(a, b)), ..Reading::with_humidity(float(c, d), float(e, f)) })
    }
}

impl Machine for Scd30 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.ask(Scd30Ask::IsNew)
        } else {
            self.last = Scd30Step::Started;
            command(Self::START, 0)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Scd30Step::Started => self.ask(Scd30Ask::Interval),
            Scd30Step::Asked(what) => {
                self.last = Scd30Step::Ready(what);
                wait(3)
            }
            Scd30Step::Ready(what) => {
                self.last = Scd30Step::Read(what);
                read(what.length())
            }
            Scd30Step::Read(Scd30Ask::Interval) => self.setting(Scd30Ask::Interval, bytes, 2),
            Scd30Step::Read(Scd30Ask::Correction) => self.setting(Scd30Ask::Correction, bytes, 1),
            Scd30Step::Read(Scd30Ask::IsNew) => match words(bytes) {
                Some([0]) => Next::Same,
                Some([_]) => self.after(Scd30Ask::IsNew),
                None => Next::Trouble(Trouble::Damaged),
            },
            Scd30Step::Read(Scd30Ask::Values) => Self::values(bytes),
            Scd30Step::Told(what) => self.after(what),
        }
    }

    fn stop(&self) -> Option<Step> {
        Some(Step::I2c { write: Bytes::new(Self::STOP), read: 0 })
    }
}

/// The SCD40 and the SCD41.
#[derive(Clone, Debug, Default)]
pub struct Scd40 {
    last: Scd40Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Scd40Step {
    #[default]
    Stopped,
    Idle,
    Started,
    AskedIsNew,
    KnowsIsNew,
    ReadIsNew,
    AskedValues,
    HasValues,
    ReadValues,
}

impl Scd40 {
    /// Unitemp sends the command that reads instead of this one, so there the chip goes on.
    const STOP: [u8; 2] = [0x3F, 0x86];
    const START: [u8; 2] = [0x21, 0xB1];
    const IS_NEW: [u8; 2] = [0xE4, 0xB8];
    const VALUES: [u8; 2] = [0xEC, 0x05];
}

impl Machine for Scd40 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.last = Scd40Step::AskedIsNew;
            write(Self::IS_NEW)
        } else {
            // While it measures it does not hear that it has to start, as after an app that was closed halfway.
            self.last = Scd40Step::Stopped;
            write(Self::STOP)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Scd40Step::Stopped => {
                self.last = Scd40Step::Idle;
                wait(500)
            }
            Scd40Step::Idle => {
                self.last = Scd40Step::Started;
                write(Self::START)
            }
            Scd40Step::Started => self.measure(true),
            Scd40Step::AskedIsNew => {
                self.last = Scd40Step::KnowsIsNew;
                wait(1)
            }
            Scd40Step::KnowsIsNew => {
                self.last = Scd40Step::ReadIsNew;
                read(3)
            }
            Scd40Step::ReadIsNew => match words(bytes) {
                // The highest five bits say nothing.
                Some([state]) if state & 0x07FF == 0 => Next::Same,
                Some([_]) => {
                    self.last = Scd40Step::AskedValues;
                    write(Self::VALUES)
                }
                None => Next::Trouble(Trouble::Damaged),
            },
            Scd40Step::AskedValues => {
                self.last = Scd40Step::HasValues;
                wait(3)
            }
            Scd40Step::HasValues => {
                self.last = Scd40Step::ReadValues;
                read(9)
            }
            Scd40Step::ReadValues => match words(bytes) {
                Some([co2, temperature, humidity]) => {
                    Next::Reading(Reading { co2: Some(f32::from(co2)), ..reading(temperature, humidity) })
                }
                None => Next::Trouble(Trouble::Damaged),
            },
        }
    }

    fn stop(&self) -> Option<Step> {
        Some(Step::I2c { write: Bytes::new(Self::STOP), read: 0 })
    }
}
