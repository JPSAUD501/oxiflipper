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

/// Where a message has its values: how many bits come after each, and how many it has.
#[derive(Clone, Copy)]
struct Layout {
    id: (u8, u8),
    /// And whether the battery is low when it is set.
    battery: (u8, bool),
    /// And the number of the first channel.
    channel: (u8, u8, u8),
    pressed: Option<u8>,
    degrees: Degrees,
    percent: (u8, u8),
}

/// Twelve bits with a temperature, in tenths of a degree.
#[derive(Clone, Copy)]
enum Degrees {
    No,
    Celsius(u8),
    /// With what is added so that no temperature is below zero, here and in the next one.
    CelsiusOver(u8, i16),
    FahrenheitOver(u8, i16),
}

const NONE: (u8, u8) = (0, 0);

/// For a sensor that has some of its values in a way of its own, this has the others. Where they are not where upstream
/// looks for them, they are where rtl_433 does.
const fn layout(sensor: Sensor) -> Layout {
    use Degrees::{Celsius, CelsiusOver, FahrenheitOver, No};
    const fn of(
        id: (u8, u8),
        battery: (u8, bool),
        channel: (u8, u8, u8),
        pressed: Option<u8>,
        degrees: Degrees,
        percent: (u8, u8),
    ) -> Layout {
        Layout { id, battery, channel, pressed, degrees, percent }
    }
    match sensor {
        Sensor::Infactory => of((32, 8), (26, true), (0, 2, 0), Some(27), FahrenheitOver(12, 900), NONE),
        Sensor::ThermoProTx4 => of((25, 8), (24, true), (21, 2, 1), Some(23), Celsius(9), (1, 8)),
        Sensor::NexusTh => of((28, 8), (27, false), (24, 2, 1), None, Celsius(12), NONE),
        Sensor::GtWt02 => of((29, 8), (28, true), (25, 2, 1), Some(27), Celsius(13), NONE),
        Sensor::GtWt03 => of((33, 8), (24, true), (21, 2, 1), Some(23), Celsius(9), NONE),
        Sensor::Acurite606Tx => of((24, 8), (23, false), (0, 0, 0), None, Celsius(8), NONE),
        Sensor::Acurite609Txc => of((32, 8), (31, true), (0, 0, 0), None, Celsius(16), (8, 8)),
        Sensor::Acurite986 => of(NONE, (14, true), (15, 1, 1), None, No, NONE),
        Sensor::LacrosseTx => of(NONE, (0, false), (0, 0, 0), None, No, NONE),
        Sensor::Tx141ThBv2 => of((32, 8), (31, true), (28, 2, 1), Some(30), CelsiusOver(16, 500), (8, 8)),
        Sensor::Oregon2 => of((16, 16), (2, true), (0, 0, 0), None, No, NONE),
        Sensor::Oregon3 => of((16, 16), (2, true), (12, 4, 0), None, No, NONE),
        Sensor::Acurite592Txr => of((40, 14), (38, false), (54, 2, 0), None, No, (24, 7)),
        Sensor::AmbientWeather => of((32, 8), (31, true), (28, 3, 1), None, FahrenheitOver(16, 400), (8, 8)),
        Sensor::SolightTe44 => of((28, 8), (27, false), (24, 2, 1), None, Celsius(12), NONE),
        // Upstream takes the first bits of the id for all of it, and one of the others for the battery.
        Sensor::AuriolHg06061 => of((29, 8), (28, false), (25, 2, 1), None, Celsius(13), (1, 7)),
        // Turned around. The two bits above the id change as time goes by, and then comes the channel. The battery is from
        // rtl_433, and upstream takes a bit of the temperature for it.
        Sensor::OregonV1 => of((0, 4), (23, true), (6, 2, 1), None, No, NONE),
        Sensor::Tx8300 => of((12, 7), (22, true), (20, 2, 0), None, No, NONE),
        Sensor::WendoxW6726 => of((24, 5), (6, true), (0, 0, 0), None, No, NONE),
        Sensor::AuriolAhfl => of((34, 8), (33, false), (30, 2, 1), Some(32), Celsius(18), (11, 7)),
        Sensor::KedsumTh => of((32, 10), (31, false), (28, 2, 1), None, No, NONE),
        // Upstream takes a bit of the sum for the battery. The id is in the part that is not kept.
        Sensor::EmosE601x => of(NONE, (2, false), (36, 2, 1), None, Celsius(24), (16, 8)),
        Sensor::Acurite5n1 => of((48, 14), (46, false), (62, 2, 0), None, No, (8, 7)),
        Sensor::Bresser3ch => of((32, 8), (31, true), (28, 2, 0), Some(30), FahrenheitOver(16, 900), (8, 8)),
        Sensor::VaunoEn8822c => of((34, 8), (6, true), (30, 2, 1), None, Celsius(18), (11, 7)),
        // Turned around.
        Sensor::Bl999 => of(NONE, (8, true), (0, 0, 0), None, Celsius(12), NONE),
    }
}

static LAYOUTS: [Layout; Sensor::ALL.len()] = {
    let mut layouts = [layout(Sensor::Infactory); _];
    let mut at = 0;
    while at < layouts.len() {
        layouts[at] = layout(Sensor::ALL[at]);
        at += 1;
    }
    layouts
};
/// The older message of a [`Sensor::Bresser3ch`], which stands in for the other one on stations that do not know it.
static OLDER_BRESSER: Layout = Layout {
    id: (28, 8),
    battery: (24, true),
    channel: (0, 0, 0),
    pressed: Some(25),
    degrees: Degrees::Celsius(12),
    percent: (0, 8),
};

/// The bits of a message.
#[derive(Clone, Copy)]
struct Message(u64);

impl Message {
    // A shift of 64 bits is ten instructions, and there are fifty of them.
    #[inline(never)]
    fn number(self, (place, count): (u8, u8)) -> u32 {
        (self.0 >> place) as u32 & ((1 << count) - 1)
    }

    fn digit(self, place: u8) -> u32 {
        self.number((place, 4))
    }

    fn is_set(self, place: u8) -> bool {
        self.number((place, 1)) != 0
    }

    /// The decimal digits at these places.
    fn decimal(self, places: [u8; 3]) -> i16 {
        places.into_iter().fold(0, |number, place| number * 10 + self.digit(place)) as i16
    }
}

fn percent(percent: u32) -> Option<u8> {
    u8::try_from(percent).ok().filter(|percent| *percent <= 100)
}

const fn low_if(is_low: bool) -> Option<Battery> {
    Some(if is_low { Battery::Low } else { Battery::Fine })
}

impl Reading {
    /// The values of a message.
    ///
    /// An [`Sensor::EmosE601x`] has its id in the part that is not kept, so that one is 0.
    pub(crate) fn of(sensor: Sensor, bits: u8, data: u64, more: Option<More>) -> Self {
        // Upstream leaves old bits above some messages.
        let data = if bits < 64 { data & ((1 << bits) - 1) } else { data };
        let message = Message(match sensor {
            Sensor::Tx141ThBv2 => data >> (bits - 40),
            Sensor::OregonV1 => (data as u32).reverse_bits().into(),
            Sensor::Bl999 => turned_bl999(data),
            _ => data,
        });
        let is_older = sensor == Sensor::Bresser3ch && bits == 36;
        let layout = if is_older { &OLDER_BRESSER } else { &LAYOUTS[sensor as usize] };
        let (battery, is_low) = layout.battery;
        let (place, count, first) = layout.channel;
        let degrees = |place| message.number((place, 12)) as i16;
        let mut said = Self {
            sensor,
            bits,
            data,
            id: message.number(layout.id),
            battery: low_if(message.is_set(battery) == is_low),
            channel: (count > 0).then(|| message.number((place, count)) as u8 + first),
            is_pressed: layout.pressed.map(|place| message.is_set(place)),
            temperature: match layout.degrees {
                Degrees::No => None,
                Degrees::Celsius(place) => Some(Temperature::from_celsius(degrees(place) << 4 >> 4)),
                Degrees::CelsiusOver(place, zero) => Some(Temperature::from_celsius(degrees(place) - zero)),
                Degrees::FahrenheitOver(place, zero) => Some(Temperature::from_fahrenheit(degrees(place) - zero)),
            },
            humidity: if layout.percent.1 > 0 { percent(message.number(layout.percent)) } else { None },
            more: None,
        };
        // What is left is in no other sensor.
        let signed =
            |is_below: bool, tenths: i16| Some(Temperature::from_celsius(if is_below { -tenths } else { tenths }));
        match sensor {
            Sensor::Infactory => said.humidity = percent(message.digit(8) * 10 + message.digit(4)),
            // The sensors without a gauge for it say 0.
            Sensor::NexusTh => {
                let humidity = message.number((0, 8));
                said.humidity = (humidity != 0).then(|| humidity.clamp(20, 95) as u8);
            }
            // Both say 10 below 20 %, and 110 above what they can measure.
            Sensor::GtWt02 => said.humidity = between(message.number((6, 7)), 90),
            Sensor::GtWt03 => said.humidity = between(message.number((25, 8)), 95),
            Sensor::Acurite986 => {
                let [first, second, degrees] =
                    [24, 16, 32].map(|place| message.number((place, 8)).reverse_bits() >> 24);
                let tenths = (degrees & 0x7F) as i16 * 10;
                said.id = first << 8 | second;
                said.temperature =
                    Some(Temperature::from_fahrenheit(if degrees & 0x80 != 0 { -tenths } else { tenths }));
            }
            Sensor::LacrosseTx => {
                said.id = message.digit(28) << 3 | message.digit(24) >> 1;
                said.battery = None;
                let tenths = message.decimal([20, 16, 12]);
                if message.digit(32) == 0 {
                    said.temperature = Some(Temperature::from_celsius(tenths - 500));
                } else {
                    said.humidity = percent(tenths as u32 / 10);
                }
            }
            Sensor::Oregon2 | Sensor::Oregon3 => {
                if sensor == Sensor::Oregon2 {
                    // One bit for each of them, and the first one also when there is none.
                    said.channel = Some((message.digit(12) | 1).ilog2() as u8 + 1);
                }
                if let Some(model) = Model::of(sensor, said.id as u16)
                    && let Some(more) = more.filter(|more| more.bits == model.bits())
                {
                    let values = more.data >> 8;
                    let (degrees, humidity) = match model {
                        Model::Temperature => (values, None),
                        Model::TemperatureAndHumidity => (values >> 8, Some(values)),
                        Model::Version3 => (values >> 12, Some(values >> 4)),
                    };
                    // Tenths, ones and tens of a degree, and then a digit whose highest bit says that it is below zero.
                    let degrees = Message(degrees);
                    said.temperature = signed(degrees.is_set(3), degrees.decimal([4, 8, 12]));
                    // Two decimal digits, the lowest one first.
                    let digits = humidity.map(Message);
                    said.humidity = digits.and_then(|digits| percent(digits.digit(0) * 10 + digits.digit(4)));
                    said.more = Some(more);
                }
            }
            Sensor::Acurite592Txr | Sensor::Acurite5n1 => {
                // The four ways to set the switch of a sensor of Acurite: C, none, B and A.
                said.channel = said.channel.map(|switch| [3, 0, 2, 1][usize::from(switch % 4)]);
                said.temperature = Some(if sensor == Sensor::Acurite5n1 {
                    let tenths = message.digit(24) << 7 | message.number((16, 7));
                    Temperature::from_fahrenheit(tenths as i16 - 400)
                } else {
                    let tenths = message.number((16, 5)) << 7 | message.number((8, 7));
                    Temperature::from_celsius(tenths as i16 - 1000)
                });
            }
            Sensor::OregonV1 => said.temperature = signed(message.is_set(21), message.decimal([16, 12, 8])),
            Sensor::Tx8300 => {
                said.battery = low_if(message.number((22, 2)) != 0);
                said.temperature = signed(message.is_set(19), message.decimal([8, 4, 0]));
                let [tens, ones] = [28, 24].map(|place| message.digit(place));
                said.humidity = percent(tens * 10 + ones).filter(|_| tens <= 9 && ones <= 9);
            }
            Sensor::WendoxW6726 => {
                let raw = message.number((14, 9)) as i16;
                let tenths = if message.is_set(23) { raw + 12 } else { raw - 500 };
                said.temperature = Some(Temperature::from_celsius(tenths.clamp(-500, 700)));
            }
            Sensor::KedsumTh => {
                // 2 is fine, 1 is weak and 0 is empty.
                said.battery = low_if(message.number((30, 2)) != 2);
                let tenths = message.digit(16) << 8 | message.digit(20) << 4 | message.digit(24);
                said.temperature = Some(Temperature::from_fahrenheit(tenths as i16 - 900));
                said.humidity = percent(message.digit(8) << 4 | message.digit(12));
            }
            Sensor::Bresser3ch if is_older => said.channel = Some(swapped(message, 26)),
            Sensor::Bl999 => {
                said.id = message.digit(0) << 4 | message.digit(4);
                said.channel = Some(swapped(message, 4));
                said.humidity = 100_u8.checked_sub((message.number((24, 8)) as i8).unsigned_abs());
            }
            _ => {}
        }
        said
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

/// A percentage that is 0 or 100 when it is outside of what the sensor can measure.
fn between(said: u32, most: u32) -> Option<u8> {
    Some(match said {
        0..=10 => 0,
        _ if said > most => 100,
        _ => said as u8,
    })
}

/// Two bits, the lowest one first.
fn swapped(message: Message, place: u8) -> u8 {
    u8::from(message.is_set(place)) << 1 | u8::from(message.is_set(place + 1))
}

/// In millimeters per second. A turn of the cups is 0.8278 km/h, and the slowest wind that turns them is 1 km/h more.
/// From rtl_433.
fn wind_of_5n1(data: u64) -> u32 {
    let turns = (data >> 32 & 0x1F) << 3 | data >> 28 & 0x7;
    if turns > 0 { (turns as u32 * 8278 + 10_000) / 36 } else { 0 }
}

/// A message of a BL999, which sends the lowest bit of each number first, turned around.
pub fn turned_bl999(data: u64) -> u64 {
    (data << 28).reverse_bits()
}

/// Tenths of a degree Celsius in the lowest 12 bits, as most sensors send them.
pub fn twos_complement(data: u64) -> Temperature {
    Temperature::from_celsius((data as i16) << 4 >> 4)
}
