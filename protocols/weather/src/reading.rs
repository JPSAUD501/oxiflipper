// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::check::sum_of_digits;
use crate::{Battery, Sensor, Temperature, Wind};

/// What a weather sensor said once. A value that its message does not have is `None`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Reading {
    pub sensor: Sensor,
    /// How many bits the message had.
    pub bits: u8,
    /// The message, the first bit highest. Of a [`Sensor::Tx8300`] and a [`Sensor::EmosE601x`] it is the part with the
    /// values, because the rest does not fit a file.
    pub data: u64,
    /// Most sensors pick another one when their battery is changed.
    pub id: u32,
    pub battery: Option<Battery>,
    /// As the sensor calls them, so some start at 0.
    pub channel: Option<u8>,
    /// Whether someone pressed the button of the sensor, which sends at once.
    pub is_pressed: Option<bool>,
    pub temperature: Option<Temperature>,
    /// In percent.
    pub humidity: Option<u8>,
    /// The part of a message of Oregon 2 or 3 that depends on the model. None if the model is not known.
    pub more: Option<More>,
}

/// The digits after the ones that every model has, the first one highest, and then two that have the sum.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct More {
    /// How many bits come before the sum.
    pub bits: u8,
    pub data: u64,
}

/// What an Oregon 2 or 3 of one model says after what they all say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    /// THR128, THN132N and the like.
    Temperature,
    /// THGN132N, THGR968 and the like.
    TemperatureAndHumidity,
    /// THGN801 and THGR810.
    Version3,
}

impl Model {
    pub const fn of(sensor: Sensor, id: u16) -> Option<Self> {
        match (sensor, id) {
            (Sensor::Oregon2, 0xEC40 | 0x9CD3 | 0xACD3 | 0xBCD3 | 0xCCD3 | 0xDCD3) => Some(Self::Temperature),
            // The second one of each is from rtl_433.
            (Sensor::Oregon2, 0x1D20 | 0x1D30) => Some(Self::TemperatureAndHumidity),
            (Sensor::Oregon3, 0xF824 | 0xF8B4) => Some(Self::Version3),
            _ => None,
        }
    }

    /// How many bits it has before the sum.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Temperature => 16,
            Self::TemperatureAndHumidity => 24,
            Self::Version3 => 28,
        }
    }
}

/// What each step of the wind gauge of an E6016 stands for, in millimeters per second. From rtl_433.
const EMOS_WIND: u32 = 295;

impl Reading {
    /// The values of a message. Where they are not where upstream looks for them, they are where rtl_433 does.
    ///
    /// An [`Sensor::EmosE601x`] has its id in the part that is not kept, so that one is 0.
    pub(crate) fn of(sensor: Sensor, bits: u8, data: u64, more: Option<More>) -> Self {
        // Upstream leaves old bits above some messages.
        let data = if bits < 64 { data & ((1 << bits) - 1) } else { data };
        let number = |place: u32, count: u32| (data >> place & ((1 << count) - 1)) as u32;
        let digit = |place: u32| number(place, 4);
        let is_set = |place: u32| data >> place & 1 != 0;
        let channel = |place: u32, count: u32| Some(number(place, count) as u8);
        let channel_from_one = |place: u32, count: u32| Some(number(place, count) as u8 + 1);
        let low_if = |is_low: bool| Some(if is_low { Battery::Low } else { Battery::Fine });
        let celsius = |place: u32| Some(twos_complement(data >> place));
        let fahrenheit = |tenths: u32, zero: i16| Some(Temperature::from_fahrenheit(tenths as i16 - zero));
        let percent = |percent: u32| u8::try_from(percent).ok().filter(|percent| *percent <= 100);
        let nothing = Self {
            sensor,
            bits,
            data,
            id: 0,
            battery: None,
            channel: None,
            is_pressed: None,
            temperature: None,
            humidity: None,
            more: None,
        };
        match sensor {
            Sensor::Infactory => Self {
                id: number(32, 8),
                battery: low_if(is_set(26)),
                channel: channel(0, 2),
                is_pressed: Some(is_set(27)),
                temperature: fahrenheit(number(12, 12), 900),
                humidity: percent(digit(8) * 10 + digit(4)),
                ..nothing
            },
            Sensor::ThermoProTx4 => Self {
                id: number(25, 8),
                battery: low_if(is_set(24)),
                channel: channel_from_one(21, 2),
                is_pressed: Some(is_set(23)),
                temperature: celsius(9),
                humidity: percent(number(1, 8)),
                ..nothing
            },
            Sensor::NexusTh => Self {
                id: number(28, 8),
                battery: low_if(!is_set(27)),
                channel: channel_from_one(24, 2),
                temperature: celsius(12),
                // The sensors without a gauge for it say 0.
                humidity: (number(0, 8) != 0).then(|| number(0, 8).clamp(20, 95) as u8),
                ..nothing
            },
            Sensor::GtWt02 => Self {
                id: number(29, 8),
                battery: low_if(is_set(28)),
                channel: channel_from_one(25, 2),
                is_pressed: Some(is_set(27)),
                temperature: celsius(13),
                // It says 10 below 20 %, and 110 above 90 %.
                humidity: match number(6, 7) {
                    0..=10 => Some(0),
                    91.. => Some(100),
                    between => percent(between),
                },
                ..nothing
            },
            Sensor::GtWt03 => Self {
                id: number(33, 8),
                battery: low_if(is_set(24)),
                channel: channel_from_one(21, 2),
                is_pressed: Some(is_set(23)),
                temperature: celsius(9),
                humidity: match number(25, 8) {
                    0..=10 => Some(0),
                    96.. => Some(100),
                    between => percent(between),
                },
                ..nothing
            },
            Sensor::Acurite606Tx => {
                Self { id: number(24, 8), battery: low_if(!is_set(23)), temperature: celsius(8), ..nothing }
            }
            Sensor::Acurite609Txc => Self {
                id: number(32, 8),
                battery: low_if(is_set(31)),
                temperature: celsius(16),
                humidity: percent(number(8, 8)),
                ..nothing
            },
            Sensor::Acurite986 => {
                let [first, second, degrees] = [24, 16, 32].map(|place| (number(place, 8) as u8).reverse_bits());
                let degrees = i16::from(degrees & 0x7F) * if degrees & 0x80 != 0 { -1 } else { 1 };
                Self {
                    id: u16::from_be_bytes([first, second]).into(),
                    battery: low_if(is_set(14)),
                    channel: channel_from_one(15, 1),
                    temperature: Some(Temperature::from_fahrenheit(degrees * 10)),
                    ..nothing
                }
            }
            Sensor::LacrosseTx => {
                let tenths = digit(20) * 100 + digit(16) * 10 + digit(12);
                let is_humidity = digit(32) != 0;
                Self {
                    id: digit(28) << 3 | digit(24) >> 1,
                    temperature: (!is_humidity).then(|| Temperature::from_celsius(tenths as i16 - 500)),
                    humidity: percent(tenths / 10).filter(|_| is_humidity),
                    ..nothing
                }
            }
            Sensor::Tx141ThBv2 => {
                let extra = u32::from(bits) - 40;
                Self {
                    id: number(32 + extra, 8),
                    battery: low_if(is_set(31 + extra)),
                    channel: channel_from_one(28 + extra, 2),
                    is_pressed: Some(is_set(30 + extra)),
                    temperature: Some(Temperature::from_celsius(number(16 + extra, 12) as i16 - 500)),
                    humidity: percent(number(8 + extra, 8)),
                    ..nothing
                }
            }
            Sensor::Oregon2 | Sensor::Oregon3 => {
                let id = number(16, 16);
                let model = Model::of(sensor, id as u16);
                let more = more.filter(|more| model.is_some_and(|model| model.bits() == more.bits));
                let values = more.map_or(0, |more| more.data >> 8);
                let (temperature, humidity) = match model.filter(|_| more.is_some()) {
                    None => (None, None),
                    Some(Model::Temperature) => (Some(turned_temperature(values)), None),
                    Some(Model::TemperatureAndHumidity) => {
                        (Some(turned_temperature(values >> 8)), percent(turned_number(values)))
                    }
                    Some(Model::Version3) => {
                        (Some(turned_temperature(values >> 12)), percent(turned_number(values >> 4)))
                    }
                };
                let position = if digit(12) == 0 { 1 } else { digit(12).ilog2() as u8 + 1 };
                Self {
                    id,
                    battery: low_if(is_set(2)),
                    channel: if sensor == Sensor::Oregon2 { Some(position) } else { channel(12, 4) },
                    temperature,
                    humidity,
                    more,
                    ..nothing
                }
            }
            Sensor::Acurite592Txr => Self {
                id: number(40, 14),
                battery: low_if(!is_set(38)),
                channel: Some(acurite_channel(number(54, 2))),
                temperature: Some(Temperature::from_celsius((number(16, 5) << 7 | number(8, 7)) as i16 - 1000)),
                humidity: percent(number(24, 7)),
                ..nothing
            },
            Sensor::Acurite5n1 => Self {
                id: number(48, 14),
                battery: low_if(!is_set(46)),
                channel: Some(acurite_channel(number(62, 2))),
                temperature: fahrenheit(number(24, 4) << 7 | number(16, 7), 400),
                humidity: percent(number(8, 7)),
                ..nothing
            },
            Sensor::AmbientWeather => Self {
                id: number(32, 8),
                battery: low_if(is_set(31)),
                channel: channel_from_one(28, 3),
                temperature: fahrenheit(number(16, 12), 400),
                humidity: percent(number(8, 8)),
                ..nothing
            },
            Sensor::SolightTe44 => Self {
                id: number(28, 8),
                battery: low_if(!is_set(27)),
                channel: channel_from_one(24, 2),
                temperature: celsius(12),
                ..nothing
            },
            Sensor::AuriolHg06061 => Self {
                // Upstream takes the first bits of the id for all of it, and one of the others for the battery.
                id: number(29, 8),
                battery: low_if(!is_set(28)),
                channel: channel_from_one(25, 2),
                temperature: celsius(13),
                humidity: percent(number(1, 7)),
                ..nothing
            },
            Sensor::OregonV1 => {
                let turned = (data as u32).reverse_bits();
                let tenths = sum_of_places(turned >> 8);
                Self {
                    // The two bits above change as time goes by, and then comes the channel.
                    id: turned & 0xF,
                    // From rtl_433. Upstream takes a bit of the temperature for it.
                    battery: low_if(turned >> 23 & 1 != 0),
                    channel: Some((turned >> 6 & 3) as u8 + 1),
                    temperature: Some(Temperature::from_celsius(if turned >> 21 & 1 != 0 { -tenths } else { tenths })),
                    ..nothing
                }
            }
            Sensor::Tx8300 => {
                let tenths = (digit(8) * 100 + digit(4) * 10 + digit(0)) as i16;
                let has_humidity = digit(28) <= 9 && digit(24) <= 9;
                Self {
                    id: number(12, 7),
                    battery: low_if(number(22, 2) != 0),
                    channel: channel(20, 2),
                    temperature: Some(Temperature::from_celsius(if is_set(19) { -tenths } else { tenths })),
                    humidity: percent(digit(28) * 10 + digit(24)).filter(|_| has_humidity),
                    ..nothing
                }
            }
            Sensor::WendoxW6726 => {
                let raw = number(14, 9) as i16;
                let tenths = if is_set(23) { raw + 12 } else { raw - 500 };
                Self {
                    id: number(24, 5),
                    battery: low_if(is_set(6)),
                    temperature: Some(Temperature::from_celsius(tenths.clamp(-500, 700))),
                    ..nothing
                }
            }
            Sensor::AuriolAhfl => Self {
                id: number(34, 8),
                battery: low_if(!is_set(33)),
                channel: channel_from_one(30, 2),
                is_pressed: Some(is_set(32)),
                temperature: celsius(18),
                humidity: percent(number(11, 7)),
                ..nothing
            },
            Sensor::KedsumTh => Self {
                id: number(32, 10),
                // 2 is fine, 1 is weak and 0 is empty.
                battery: low_if(number(30, 2) != 2),
                channel: channel_from_one(28, 2),
                temperature: fahrenheit(digit(16) << 8 | digit(20) << 4 | digit(24), 900),
                humidity: percent(digit(8) << 4 | digit(12)),
                ..nothing
            },
            Sensor::EmosE601x => Self {
                // Upstream takes a bit of the sum for it.
                battery: low_if(!is_set(2)),
                channel: channel_from_one(36, 2),
                temperature: celsius(24),
                humidity: percent(number(16, 8)),
                ..nothing
            },
            // The older message, which stands in for the other one on stations that do not know it.
            Sensor::Bresser3ch if bits == 36 => Self {
                id: number(28, 8),
                battery: low_if(is_set(24)),
                channel: Some((number(26, 1) << 1 | number(27, 1)) as u8),
                is_pressed: Some(is_set(25)),
                temperature: celsius(12),
                humidity: percent(number(0, 8)),
                ..nothing
            },
            Sensor::Bresser3ch => Self {
                id: number(32, 8),
                battery: low_if(is_set(31)),
                channel: channel(28, 2),
                is_pressed: Some(is_set(30)),
                temperature: fahrenheit(number(16, 12), 900),
                humidity: percent(number(8, 8)),
                ..nothing
            },
            Sensor::VaunoEn8822c => Self {
                id: number(34, 8),
                battery: low_if(is_set(6)),
                channel: channel_from_one(30, 2),
                temperature: celsius(18),
                humidity: percent(number(11, 7)),
                ..nothing
            },
            Sensor::Bl999 => {
                let turned = turned_bl999(data);
                let number = |place: u32, count: u32| (turned >> place & ((1 << count) - 1)) as u32;
                Self {
                    id: number(0, 4) << 4 | number(4, 4),
                    battery: low_if(number(8, 1) != 0),
                    channel: Some((number(4, 1) << 1 | number(5, 1)) as u8),
                    temperature: Some(twos_complement(turned >> 12)),
                    humidity: 100_u8.checked_sub((number(24, 8) as i8).unsigned_abs()),
                    ..nothing
                }
            }
        }
    }

    /// The part of this that its message does not have, as one number, for whoever keeps many readings in little room.
    /// [`Reading::again`] takes it with the message.
    pub fn beside(&self) -> u64 {
        match self.sensor {
            Sensor::EmosE601x => self.id.into(),
            Sensor::Oregon2 | Sensor::Oregon3 => self.more.map_or(0, |more| u64::from(more.bits) << 56 | more.data),
            Sensor::LacrosseTx => {
                let temperature = self.temperature.map_or(0, |temperature| 1 << 32 | u64::from(temperature.to_bits()));
                self.humidity.map_or(0, |percent| (1 << 8 | u64::from(percent)) << 40) | temperature
            }
            _ => 0,
        }
    }

    /// The reading that this message came from, with what [`Reading::beside`] said of it.
    pub fn again(sensor: Sensor, bits: u8, data: u64, beside: u64) -> Self {
        let more = More { bits: (beside >> 56) as u8, data: beside & ((1 << 56) - 1) };
        let is_oregon = matches!(sensor, Sensor::Oregon2 | Sensor::Oregon3);
        let mut reading = Self::of(sensor, bits, data, (is_oregon && beside != 0).then_some(more));
        match sensor {
            Sensor::EmosE601x => reading.id = beside as u32,
            Sensor::LacrosseTx => {
                reading.temperature = (beside >> 32 & 1 != 0).then(|| Temperature::from_bits(beside as u32));
                reading.humidity = (beside >> 48 & 1 != 0).then_some((beside >> 40) as u8);
            }
            _ => {}
        }
        reading
    }

    /// The wind, if the sensor has a gauge for it. An E6018 has none and says the same as an E6016 in a calm from the
    /// north, so neither gives anything then.
    pub fn wind(&self) -> Option<Wind> {
        match self.sensor {
            Sensor::Acurite5n1 => Some(Wind { speed: wind_of_5n1(self.data), direction: None }),
            Sensor::EmosE601x => {
                let speed = (self.data >> 8 & 0xFF) as u32 * EMOS_WIND;
                let direction = (self.data >> 4 & 0xF) as u16 * 225;
                (speed != 0 || direction != 0).then_some(Wind { speed, direction: Some(direction) })
            }
            _ => None,
        }
    }

    /// Whether the sum is right. None where a wrong one is not heard to begin with, and where nothing can tell.
    ///
    /// Upstream also shows and saves messages of Oregon 2 and 3 with a wrong sum, so an opened file can have one.
    pub fn checksum(&self) -> Option<bool> {
        let more = self.more?;
        let (values, sent) = (more.data >> 8, more.data as u8);
        let sum = sum_of_digits(self.data, 8) + sum_of_digits(values, u32::from(more.bits) / 4);
        Some(match Model::of(self.sensor, self.id as u16)? {
            // One more digit, of how pleasant the air is, comes before the sum, whose second digit is then cut off.
            // From rtl_433.
            Model::TemperatureAndHumidity => (sum + u32::from(sent >> 4)) as u8 & 0xF == sent & 0xF,
            Model::Temperature | Model::Version3 => (sum as u8).rotate_left(4) == sent,
        })
    }
}

/// The four ways to set the switch of a sensor of Acurite: C, none, B and A.
fn acurite_channel(switch: u32) -> u8 {
    match switch {
        0 => 3,
        1 => 0,
        2 => 2,
        _ => 1,
    }
}

/// In millimeters per second. A turn of the cups is 0.8278 km/h, and the slowest wind that turns them is 1 km/h more.
/// From rtl_433.
fn wind_of_5n1(data: u64) -> u32 {
    let turns = (data >> 32 & 0x1F) << 3 | data >> 28 & 0x7;
    if turns > 0 { (turns as u32 * 8278 + 10_000) / 36 } else { 0 }
}

/// Three decimal digits of a number, the lowest one lowest.
fn sum_of_places(number: u32) -> i16 {
    ((number >> 8 & 0xF) * 100 + (number >> 4 & 0xF) * 10 + (number & 0xF)) as i16
}

/// Two decimal digits, the lowest one first.
fn turned_number(digits: u64) -> u32 {
    ((digits & 0xF) * 10 + (digits >> 4 & 0xF)) as u32
}

/// Tenths, ones and tens of a degree, and then a digit whose highest bit says that it is below zero.
fn turned_temperature(digits: u64) -> Temperature {
    let tenths = ((digits >> 4 & 0xF) * 100 + (digits >> 8 & 0xF) * 10 + (digits >> 12 & 0xF)) as i16;
    Temperature::from_celsius(if digits & 0x8 != 0 { -tenths } else { tenths })
}

/// A message of a BL999, which sends the lowest bit of each number first, turned around.
pub fn turned_bl999(data: u64) -> u64 {
    (data << 28).reverse_bits()
}

/// Tenths of a degree Celsius in the lowest 12 bits, as most sensors send them.
pub fn twos_complement(data: u64) -> Temperature {
    Temperature::from_celsius((data as i16) << 4 >> 4)
}
