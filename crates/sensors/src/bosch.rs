// SPDX-License-Identifier: GPL-3.0-only

//! The sensors of Bosch for the pressure of the air. Each chip is a little different, and says so in numbers that it was
//! given in the factory. What it measures means nothing without them.
//!
//! Unitemp reads these numbers again each minute. They never change, so here they are read when the chip is started, and
//! a chip that was changed for another one is started again.

use core::num::Wrapping;

use crate::machine::{Machine, ask, wait, word, write};
use crate::{Bytes, Next, Reading, Step, Trouble};

const ID: u8 = 0xD0;
/// Starts the chip as if it had just got power.
const RESET: [u8; 2] = [0xE0, 0xB6];

/// The numbers of 32 bits with which the datasheets work. No chip has numbers that make them go round, and a damaged
/// answer that does gives a wrong result and nothing worse.
type Number = Wrapping<i32>;

fn number(from: impl Into<i32>) -> Number {
    Wrapping(from.into())
}

/// Two bytes, the low one first.
fn low_word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// What was measured, in the highest 20 bits of three bytes.
fn measured(bytes: &[u8], at: usize) -> i32 {
    i32::from(bytes[at]) << 12 | i32::from(bytes[at + 1]) << 4 | i32::from(bytes[at + 2]) >> 4
}

/// The BMP180, and the BMP085 before it.
#[derive(Clone, Debug, Default)]
pub struct Bmp180 {
    factory: Bmp180Factory,
    last: Bmp180Step,
}

#[derive(Clone, Copy, Debug, Default)]
enum Bmp180Step {
    #[default]
    Reset,
    Ready,
    Identified,
    ReadFactory,
    AskedTemperature,
    MeasuredTemperature,
    ReadTemperature,
    AskedPressure {
        temperature: u16,
    },
    MeasuredPressure {
        temperature: u16,
    },
    ReadPressure {
        temperature: u16,
    },
}

/// The names are those of the datasheet.
#[derive(Clone, Copy, Debug, Default)]
struct Bmp180Factory {
    ac1: i16,
    ac2: i16,
    ac3: i16,
    ac4: u16,
    ac5: u16,
    ac6: u16,
    b1: i16,
    b2: i16,
    mc: i16,
    md: i16,
}

impl Bmp180Factory {
    /// None when one of them is all zeros or all ones, which the datasheet rules out.
    fn read(bytes: &[u8]) -> Option<Self> {
        if (0..11).any(|at| matches!(word(bytes, at * 2), 0 | 0xFFFF)) {
            return None;
        }
        let signed = |at: usize| word(bytes, at).cast_signed();
        Some(Self {
            ac1: signed(0),
            ac2: signed(2),
            ac3: signed(4),
            ac4: word(bytes, 6),
            ac5: word(bytes, 8),
            ac6: word(bytes, 10),
            b1: signed(12),
            b2: signed(14),
            // At 16 is one that no formula has.
            mc: signed(18),
            md: signed(20),
        })
    }

    /// In tenths of a degree and in pascals. `finer` is how often the pressure was measured, as a power of two.
    fn reading(&self, temperature: u16, pressure: i32, finer: usize) -> Option<(i32, i32)> {
        let x1 = ((number(temperature) - number(self.ac6)) * number(self.ac5)) >> 15;
        let below = x1 + number(self.md);
        if below.0 == 0 {
            return None;
        }
        let b5 = x1 + (number(self.mc) << 11) / below;
        let tenths = (b5 + number(8)) >> 4;

        let b6 = b5 - number(4000);
        let square = (b6 * b6) >> 12;
        let x3 = ((number(self.b2) * square) >> 11) + ((number(self.ac2) * b6) >> 11);
        let b3 = (((number(self.ac1) * number(4) + x3) << finer) + number(2)) >> 2;
        let x3 = (((number(self.ac3) * b6) >> 13) + ((number(self.b1) * square) >> 16) + number(2)) >> 2;
        let unsigned = |number: Number| Wrapping(number.0.cast_unsigned());
        let b4 = (Wrapping(u32::from(self.ac4)) * unsigned(x3 + number(32_768))) >> 15;
        if b4.0 == 0 {
            return None;
        }
        let b7 = unsigned(Wrapping(pressure) - b3) * Wrapping(50_000 >> finer);
        let rough = if b7.0 < 0x8000_0000 { b7 * Wrapping(2) / b4 } else { b7 / b4 * Wrapping(2) };
        let rough = Wrapping(rough.0.cast_signed());
        let x1 = ((rough >> 8) * (rough >> 8) * number(3038)) >> 16;
        let x2 = (number(-7357) * rough) >> 16;
        Some((tenths.0, (rough + ((x1 + x2 + number(3791)) >> 4)).0))
    }
}

impl Bmp180 {
    const IS: u8 = 0x55;
    const FACTORY: u8 = 0xAA;
    const CONTROL: u8 = 0xF4;
    const RESULT: u8 = 0xF6;
    const TEMPERATURE: u8 = 0x2E;
    /// Eight times, which is the best that it can.
    const FINER: u8 = 3;
    const PRESSURE: u8 = 0x34 | Self::FINER << 6;
}

impl Machine for Bmp180 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.last = Bmp180Step::AskedTemperature;
            write([Self::CONTROL, Self::TEMPERATURE])
        } else {
            self.last = Bmp180Step::Reset;
            write(RESET)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Bmp180Step::Reset => {
                self.last = Bmp180Step::Ready;
                wait(10)
            }
            Bmp180Step::Ready => {
                self.last = Bmp180Step::Identified;
                ask([ID], 1)
            }
            Bmp180Step::Identified if bytes[0] != Self::IS => Next::Trouble(Trouble::OtherChip { id: bytes[0].into() }),
            Bmp180Step::Identified => {
                self.last = Bmp180Step::ReadFactory;
                ask([Self::FACTORY], 22)
            }
            Bmp180Step::ReadFactory => match Bmp180Factory::read(bytes) {
                Some(factory) => {
                    self.factory = factory;
                    self.measure(true)
                }
                None => Next::Trouble(Trouble::Damaged),
            },
            Bmp180Step::AskedTemperature => {
                self.last = Bmp180Step::MeasuredTemperature;
                wait(5)
            }
            Bmp180Step::MeasuredTemperature => {
                self.last = Bmp180Step::ReadTemperature;
                ask([Self::RESULT], 2)
            }
            Bmp180Step::ReadTemperature => {
                self.last = Bmp180Step::AskedPressure { temperature: word(bytes, 0) };
                write([Self::CONTROL, Self::PRESSURE])
            }
            Bmp180Step::AskedPressure { temperature } => {
                self.last = Bmp180Step::MeasuredPressure { temperature };
                wait(26)
            }
            Bmp180Step::MeasuredPressure { temperature } => {
                self.last = Bmp180Step::ReadPressure { temperature };
                ask([Self::RESULT], 3)
            }
            Bmp180Step::ReadPressure { temperature } => {
                let pressure = i32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]) >> (8 - Self::FINER);
                match self.factory.reading(temperature, pressure, Self::FINER.into()) {
                    Some((tenths, pascals)) => Next::Reading(Reading {
                        pressure: Some(pascals as f32),
                        ..Reading::temperature(tenths as f32 / 10.0)
                    }),
                    None => Next::Trouble(Trouble::Damaged),
                }
            }
        }
    }
}

/// The BMP280, and the BME280, which has the humidity too.
#[derive(Clone, Debug)]
pub struct Bmx280 {
    has_humidity: bool,
    factory: Bmx280Factory,
    last: Bmx280Step,
}

#[derive(Clone, Copy, Debug)]
enum Bmx280Step {
    Reset,
    Ready,
    Identified,
    SetFilter,
    SetHumidity,
    Started,
    ReadFactory,
    ReadFirstOfHumidity,
    ReadRestOfHumidity,
    MeasuredOnce,
    ReadControl,
    Read,
}

/// The names are those of the datasheet.
#[derive(Clone, Copy, Debug, Default)]
struct Bmx280Factory {
    t1: u16,
    t2: i16,
    t3: i16,
    p1: u16,
    /// From P2 to P9.
    p: [i16; 8],
    h1: u8,
    h2: i16,
    h3: u8,
    h4: i16,
    h5: i16,
    h6: i8,
}

impl Bmx280Factory {
    /// Both begin with it: it is warmer than the pressure and the humidity take for given by so much.
    fn warmth(&self, measured: i32) -> Number {
        let (measured, t1) = (Wrapping(measured), number(self.t1));
        let first = (((measured >> 3) - (t1 << 1)) * number(self.t2)) >> 11;
        let off = (measured >> 4) - t1;
        first + ((((off * off) >> 12) * number(self.t3)) >> 14)
    }

    /// In pascals. None when the numbers divide by nothing.
    fn pressure(&self, warmth: Number, measured: i32) -> Option<u32> {
        let [p2, p3, p4, p5, p6, p7, p8, p9] = self.p.map(number);
        let off = (warmth >> 1) - number(64_000);
        let square = (off >> 2) * (off >> 2);
        let below = (((p3 * (square >> 13)) >> 3) + ((p2 * off) >> 1)) >> 18;
        let below = ((number(32_768) + below) * number(self.p1)) >> 15;
        if below.0 == 0 {
            return None;
        }
        let shift = (square >> 11) * p6 + ((off * p5) << 1);
        let shift = (shift >> 2) + (p4 << 16);

        let unsigned = |number: Number| Wrapping(number.0.cast_unsigned());
        let above = unsigned(number(1_048_576) - Wrapping(measured) - (shift >> 12)) * Wrapping(3125);
        let below = unsigned(below);
        let rough = if above.0 < 0x8000_0000 { (above << 1) / below } else { above / below * Wrapping(2) };
        let square = Wrapping((((rough >> 3) * (rough >> 3)) >> 13).0.cast_signed());
        let first = (p9 * square) >> 12;
        let second = (Wrapping((rough >> 2).0.cast_signed()) * p8) >> 13;
        Some((Wrapping(rough.0.cast_signed()) + ((first + second + p7) >> 4)).0.cast_unsigned())
    }

    /// In percent.
    fn humidity(&self, warmth: Number, measured: u16) -> f32 {
        let off = warmth - number(76_800);
        let left = (number(measured) << 14) - (number(self.h4) << 20) - number(self.h5) * off;
        let left = (left + number(16_384)) >> 15;
        let right = ((off * number(self.h3)) >> 11) + number(32_768);
        let right = (((off * number(self.h6)) >> 10) * right) >> 10;
        let right = ((right + number(2_097_152)) * number(self.h2) + number(8_192)) >> 14;
        let whole = left * right;
        let whole = whole - (((((whole >> 15) * (whole >> 15)) >> 7) * number(self.h1)) >> 4);
        (whole.0.clamp(0, 100 << 22) >> 12) as f32 / 1024.0
    }
}

impl Bmx280 {
    const IS_BMP280: u8 = 0x58;
    const IS_BME280: u8 = 0x60;
    const FACTORY: u8 = 0x88;
    const FACTORY_H1: u8 = 0xA1;
    const FACTORY_H2: u8 = 0xE1;
    const CONTROL_HUMIDITY: u8 = 0xF2;
    const CONTROL: u8 = 0xF4;
    const CONFIGURATION: u8 = 0xF5;
    const RESULT: u8 = 0xF7;
    /// The temperature twice, the pressure four times, and again and again by itself.
    const WORKS: u8 = 0b0100_1111;
    const SLEEPS: u8 = 0;
    /// Half a second from one to the next, and a filter over 16 of them.
    const FILTER: u8 = 0b1001_0000;
    /// Once.
    const HUMIDITY: u8 = 0b001;
    /// How long the first measurement takes, at most.
    const TAKES_MS: u16 = 20;

    pub fn new(has_humidity: bool) -> Self {
        Self { has_humidity, factory: Bmx280Factory::default(), last: Bmx280Step::Reset }
    }
}

impl Machine for Bmx280 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.last = Bmx280Step::ReadControl;
            ask([Self::CONTROL], 1)
        } else {
            self.last = Bmx280Step::Reset;
            write(RESET)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Bmx280Step::Reset => {
                self.last = Bmx280Step::Ready;
                wait(2)
            }
            Bmx280Step::Ready => {
                self.last = Bmx280Step::Identified;
                ask([ID], 1)
            }
            // A BMP280 is often sold as a BME280. Unitemp then shows a humidity that nobody measured.
            Bmx280Step::Identified
                if !(bytes[0] == Self::IS_BME280 || bytes[0] == Self::IS_BMP280 && !self.has_humidity) =>
            {
                Next::Trouble(Trouble::OtherChip { id: bytes[0].into() })
            }
            // Once it works by itself, it may not hear this any more. So it comes first here, and last in Unitemp.
            Bmx280Step::Identified => {
                self.last = Bmx280Step::SetFilter;
                write([Self::CONFIGURATION, Self::FILTER])
            }
            // It counts from the next time that the control is written.
            Bmx280Step::SetFilter if self.has_humidity => {
                self.last = Bmx280Step::SetHumidity;
                write([Self::CONTROL_HUMIDITY, Self::HUMIDITY])
            }
            Bmx280Step::SetFilter | Bmx280Step::SetHumidity => {
                self.last = Bmx280Step::Started;
                write([Self::CONTROL, Self::WORKS])
            }
            Bmx280Step::Started => {
                self.last = Bmx280Step::ReadFactory;
                ask([Self::FACTORY], 24)
            }
            Bmx280Step::ReadFactory => {
                let signed = |at: usize| low_word(bytes, at).cast_signed();
                self.factory = Bmx280Factory {
                    t1: low_word(bytes, 0),
                    t2: signed(2),
                    t3: signed(4),
                    p1: low_word(bytes, 6),
                    p: core::array::from_fn(|at| signed(8 + at * 2)),
                    ..Bmx280Factory::default()
                };
                if self.has_humidity {
                    self.last = Bmx280Step::ReadFirstOfHumidity;
                    ask([Self::FACTORY_H1], 1)
                } else {
                    self.last = Bmx280Step::MeasuredOnce;
                    wait(Self::TAKES_MS)
                }
            }
            Bmx280Step::ReadFirstOfHumidity => {
                self.factory.h1 = bytes[0];
                self.last = Bmx280Step::ReadRestOfHumidity;
                ask([Self::FACTORY_H2], 7)
            }
            Bmx280Step::ReadRestOfHumidity => {
                // H4 and H5 have 12 bits with a sign, and share the byte in the middle. Unitemp takes the wrong half of it
                // for H5, and loses the sign of both.
                let twelve = |high: u8, low: u8| i16::from(high.cast_signed()) << 4 | i16::from(low);
                self.factory.h2 = low_word(bytes, 0).cast_signed();
                self.factory.h3 = bytes[2];
                self.factory.h4 = twelve(bytes[3], bytes[4] & 0x0F);
                self.factory.h5 = twelve(bytes[5], bytes[4] >> 4);
                self.factory.h6 = bytes[6].cast_signed();
                self.last = Bmx280Step::MeasuredOnce;
                wait(Self::TAKES_MS)
            }
            Bmx280Step::MeasuredOnce => self.measure(true),
            // It lost its power since it was started, and sleeps.
            Bmx280Step::ReadControl if bytes[0] == Self::SLEEPS => Next::Trouble(Trouble::NoAnswer),
            Bmx280Step::ReadControl => {
                self.last = Bmx280Step::Read;
                // All at once, so that they are of the same measurement.
                ask([Self::RESULT], if self.has_humidity { 8 } else { 6 })
            }
            Bmx280Step::Read => {
                let warmth = self.factory.warmth(measured(bytes, 3));
                let Some(pressure) = self.factory.pressure(warmth, measured(bytes, 0)) else {
                    return Next::Trouble(Trouble::Damaged);
                };
                let hundredths = (warmth * number(5) + number(128)) >> 8;
                Next::Reading(Reading {
                    humidity: self.has_humidity.then(|| self.factory.humidity(warmth, word(bytes, 6))),
                    pressure: Some(pressure as f32),
                    ..Reading::temperature(hundredths.0 as f32 / 100.0)
                })
            }
        }
    }

    fn stop(&self) -> Option<Step> {
        Some(Step::I2c { write: Bytes::new([Self::CONTROL, Self::SLEEPS]), read: 0 })
    }
}

/// The BME680, without its sensor for gas, which Unitemp does not read either.
#[derive(Clone, Debug, Default)]
pub struct Bme680 {
    factory: Bme680Factory,
    last: Bme680Step,
    tries: u8,
}

#[derive(Clone, Copy, Debug, Default)]
enum Bme680Step {
    #[default]
    Reset,
    Ready,
    Identified,
    SetFilter,
    SetHumidity,
    ReadFactory,
    ReadRestOfFactory,
    Asked,
    Measured,
    Read,
}

/// The names are those of Bosch's driver.
#[derive(Clone, Copy, Debug, Default)]
struct Bme680Factory {
    t1: u16,
    t2: i16,
    t3: i8,
    p1: u16,
    p2: i16,
    p3: i8,
    p4: i16,
    p5: i16,
    p6: i8,
    p7: i8,
    p8: i16,
    p9: i16,
    p10: u8,
    h1: u16,
    h2: u16,
    h3: i8,
    h4: i8,
    h5: i8,
    h6: u8,
    h7: i8,
}

impl Bme680Factory {
    fn read_first(&mut self, bytes: &[u8]) {
        let signed = |at: usize| low_word(bytes, at).cast_signed();
        self.t2 = signed(1);
        self.t3 = bytes[3].cast_signed();
        self.p1 = low_word(bytes, 5);
        self.p2 = signed(7);
        self.p3 = bytes[9].cast_signed();
        self.p4 = signed(11);
        self.p5 = signed(13);
        self.p7 = bytes[15].cast_signed();
        self.p6 = bytes[16].cast_signed();
        self.p8 = signed(19);
        self.p9 = signed(21);
        self.p10 = bytes[23];
    }

    fn read_rest(&mut self, bytes: &[u8]) {
        // Two of them have 12 bits and share the byte in the middle.
        self.h2 = u16::from(bytes[0]) << 4 | u16::from(bytes[1] >> 4);
        self.h1 = u16::from(bytes[2]) << 4 | u16::from(bytes[1] & 0x0F);
        self.h3 = bytes[3].cast_signed();
        self.h4 = bytes[4].cast_signed();
        self.h5 = bytes[5].cast_signed();
        self.h6 = bytes[6];
        self.h7 = bytes[7].cast_signed();
        self.t1 = low_word(bytes, 8);
    }

    /// In parts of a degree Celsius, 5120 of them.
    fn warmth(&self, measured: i32) -> f32 {
        let off = measured as f32 / 16_384.0 - f32::from(self.t1) / 1_024.0;
        off * f32::from(self.t2) + (off / 8.0) * (off / 8.0) * (f32::from(self.t3) * 16.0)
    }

    /// In pascals. None when the numbers divide by nothing.
    fn pressure(&self, warmth: f32, measured: i32) -> Option<f32> {
        let off = warmth / 2.0 - 64_000.0;
        let shift = off * off * (f32::from(self.p6) / 131_072.0) + off * f32::from(self.p5) * 2.0;
        let shift = shift / 4.0 + f32::from(self.p4) * 65_536.0;
        let below = (f32::from(self.p3) * off * off / 16_384.0 + f32::from(self.p2) * off) / 524_288.0;
        let below = (1.0 + below / 32_768.0) * f32::from(self.p1);
        if below as i32 == 0 {
            return None;
        }
        let rough = (1_048_576.0 - measured as f32 - shift / 4_096.0) * 6_250.0 / below;
        let first = f32::from(self.p9) * rough * rough / 2_147_483_648.0;
        let second = rough * (f32::from(self.p8) / 32_768.0);
        let part = rough / 256.0;
        let third = part * part * part * (f32::from(self.p10) / 131_072.0);
        Some(rough + (first + second + third + f32::from(self.p7) * 128.0) / 16.0)
    }

    /// In percent.
    fn humidity(&self, warmth: f32, measured: u16) -> f32 {
        let celsius = warmth / 5_120.0;
        let off = f32::from(measured) - (f32::from(self.h1) * 16.0 + f32::from(self.h3) / 2.0 * celsius);
        let slope =
            1.0 + f32::from(self.h4) / 16_384.0 * celsius + f32::from(self.h5) / 1_048_576.0 * celsius * celsius;
        let rough = off * (f32::from(self.h2) / 262_144.0 * slope);
        let bend = f32::from(self.h6) / 16_384.0 + f32::from(self.h7) / 2_097_152.0 * celsius;
        (rough + bend * rough * rough).clamp(0.0, 100.0)
    }
}

impl Bme680 {
    const IS: u8 = 0x61;
    const FACTORY: u8 = 0x89;
    const REST_OF_FACTORY: u8 = 0xE1;
    const CONTROL_HUMIDITY: u8 = 0x72;
    const CONTROL: u8 = 0x74;
    const CONFIGURATION: u8 = 0x75;
    /// How far it is, and then all that it measured.
    const STATUS: u8 = 0x1D;
    const IS_MEASURING: u8 = 0x20;
    /// The temperature twice, the pressure four times, and only now.
    const MEASURE: u8 = 0b0100_1101;
    const SLEEPS: u8 = 0;
    /// Over 16 measurements.
    const FILTER: u8 = 0b0001_0000;
    /// Once.
    const HUMIDITY: u8 = 0b001;
}

impl Machine for Bme680 {
    fn measure(&mut self, is_started: bool) -> Next {
        if is_started {
            self.tries = 0;
            self.last = Bme680Step::Asked;
            write([Self::CONTROL, Self::MEASURE])
        } else {
            self.last = Bme680Step::Reset;
            write(RESET)
        }
    }

    fn reply(&mut self, bytes: &[u8]) -> Next {
        match self.last {
            Bme680Step::Reset => {
                self.last = Bme680Step::Ready;
                wait(5)
            }
            Bme680Step::Ready => {
                self.last = Bme680Step::Identified;
                ask([ID], 1)
            }
            Bme680Step::Identified if bytes[0] != Self::IS => Next::Trouble(Trouble::OtherChip { id: bytes[0].into() }),
            Bme680Step::Identified => {
                self.last = Bme680Step::SetFilter;
                write([Self::CONFIGURATION, Self::FILTER])
            }
            Bme680Step::SetFilter => {
                self.last = Bme680Step::SetHumidity;
                write([Self::CONTROL_HUMIDITY, Self::HUMIDITY])
            }
            Bme680Step::SetHumidity => {
                self.last = Bme680Step::ReadFactory;
                ask([Self::FACTORY], 25)
            }
            Bme680Step::ReadFactory => {
                self.factory.read_first(bytes);
                self.last = Bme680Step::ReadRestOfFactory;
                ask([Self::REST_OF_FACTORY], 16)
            }
            Bme680Step::ReadRestOfFactory => {
                self.factory.read_rest(bytes);
                self.measure(true)
            }
            Bme680Step::Asked => {
                self.last = Bme680Step::Measured;
                wait(20)
            }
            Bme680Step::Measured => {
                self.last = Bme680Step::Read;
                ask([Self::STATUS], 10)
            }
            Bme680Step::Read if bytes[0] & Self::IS_MEASURING != 0 => {
                self.tries += 1;
                if self.tries > 10 {
                    return Next::Trouble(Trouble::TooSlow);
                }
                self.last = Bme680Step::Measured;
                wait(10)
            }
            Bme680Step::Read => {
                let warmth = self.factory.warmth(measured(bytes, 5));
                match self.factory.pressure(warmth, measured(bytes, 2)) {
                    Some(pressure) => Next::Reading(Reading {
                        pressure: Some(pressure),
                        ..Reading::with_humidity(warmth / 5_120.0, self.factory.humidity(warmth, word(bytes, 8)))
                    }),
                    None => Next::Trouble(Trouble::Damaged),
                }
            }
        }
    }

    fn stop(&self) -> Option<Step> {
        Some(Step::I2c { write: Bytes::new([Self::CONTROL, Self::SLEEPS]), read: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of its datasheet, which measures the pressure only once.
    #[test]
    fn a_bmp180_as_in_its_datasheet() {
        let factory = Bmp180Factory {
            ac1: 408,
            ac2: -72,
            ac3: -14_383,
            ac4: 32_741,
            ac5: 32_757,
            ac6: 23_153,
            b1: 6_190,
            b2: 4,
            mc: -8_711,
            md: 2_868,
        };
        assert_eq!(factory.reading(27_898, 23_843, 0), Some((150, 69_964)));
    }

    /// The example of the datasheet of the BMP280.
    #[test]
    fn a_bmp280_as_in_its_datasheet() {
        let factory = Bmx280Factory {
            t1: 27_504,
            t2: 26_435,
            t3: -1_000,
            p1: 36_477,
            p: [-10_685, 3_024, 2_855, 140, -7, 15_500, -14_600, 6_000],
            ..Bmx280Factory::default()
        };
        let warmth = factory.warmth(519_888);
        assert_eq!(warmth.0, 128_422);
        assert_eq!(factory.pressure(warmth, 415_148), Some(100_656));
    }
}
