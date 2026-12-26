// SPDX-License-Identifier: GPL-3.0-only

//! The files that keep one message of a sensor.

use oxiflipper_files::{Data, Decimal, Error, Fault, Field, Header, Kind, Line, Part};
use oxiflipper_subghz::{Radio, RadioReader};

use crate::{Battery, More, Reading, Sensor, Temperature, Tire, TireSensor};

/// All that a file says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saved {
    pub radio: Radio,
    pub heard: Heard,
    /// When it was heard, in seconds since 1970 on the clock of the device.
    pub time: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    Weather(Reading),
    Tire(Tire),
}

const WEATHER_FILE: &str = "Flipper Weather Station Key File";
const TIRE_FILE: &str = "Flipper Tire Pressure Monitoring System Key File";
/// Upstream's own app for remotes hears the same sensors, and saves them with the same fields in a file of its own.
const REMOTE_FILE: &str = "Flipper SubGhz Key File";
/// The protocol says what the file is about, so any of them opens the same things.
const KINDS: &[Kind<()>] = &[
    Kind { name: WEATHER_FILE, versions: 1..=1, kind: () },
    Kind { name: TIRE_FILE, versions: 1..=1, kind: () },
    Kind { name: REMOTE_FILE, versions: 1..=1, kind: () },
];

/// What a file has where a sensor does not say something.
const NONE: u32 = 255;
const NO_TEMPERATURE: Decimal = Decimal(-273_000_000);

#[derive(Clone, Copy, Debug)]
enum Named {
    Weather(Sensor),
    Tire(TireSensor),
}

/// Reads a file of a weather or a tire sensor. The fields may come in any order.
///
/// What a sensor said is worked out from its message again, so a value that upstream got wrong is right here. The file
/// only fills in what its message does not have: the id of an EMOS E601x, and for a LaCrosse, which says the temperature
/// and the humidity in two messages, the other one.
#[derive(Debug)]
pub struct SavedReader {
    /// The first one, which every later answer repeats.
    error: Option<Error>,
    header: Header<()>,
    has_header: bool,
    line: u32,
    radio: RadioReader,
    named: Option<Named>,
    id: Option<u32>,
    /// With its line, for when the sensor has no such messages.
    bits: Option<(u32, u32)>,
    data: Option<u64>,
    time: Option<u32>,
    temperature: Option<Temperature>,
    humidity: Option<u32>,
    more_bits: Option<u8>,
    more_data: Option<u64>,
}

impl SavedReader {
    pub fn new() -> Self {
        Self {
            error: None,
            header: Header::new(KINDS),
            has_header: false,
            line: 1,
            radio: RadioReader::default(),
            named: None,
            id: None,
            bits: None,
            data: None,
            time: None,
            temperature: None,
            humidity: None,
            more_bits: None,
            more_data: None,
        }
    }

    /// An error is about the whole file, which is then not opened.
    pub fn read(&mut self, part: &Part<'_>) -> Result<(), Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.take(part).inspect_err(|error| self.error = Some(*error))
    }

    fn take(&mut self, part: &Part<'_>) -> Result<(), Error> {
        self.line = part.place.line;
        if !self.has_header {
            self.has_header = self.header.read(part)?.is_some();
            return Ok(());
        }
        if self.radio.read(part)? {
            return Ok(());
        }
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        // Of a line that is there twice the first counts.
        match key {
            "Protocol" => {
                let name = value.text()?;
                let named =
                    Sensor::named(name).map(Named::Weather).or_else(|| TireSensor::named(name).map(Named::Tire));
                self.named = self.named.or(Some(named.ok_or(value.error(Fault::Unknown))?));
            }
            "Id" => self.id = self.id.or(Some(value.numbers().one()?)),
            "Bit" => self.bits = self.bits.or(Some((value.numbers().one()?, part.place.line))),
            "Data" => self.data = self.data.or(Some(u64::from_be_bytes(value.bytes().all()?))),
            "Ts" => self.time = self.time.or(Some(value.numbers().one()?)),
            "Temp" => {
                // Upstream writes a number of twenty digits for a tire below 0 °C, and that file still opens.
                let celsius = value.decimals().one().ok().flatten();
                self.temperature = self.temperature.or(celsius.and_then(Temperature::from_decimal));
            }
            "Hum" => self.humidity = self.humidity.or(Some(value.numbers().one()?)),
            "VarBits" => self.more_bits = self.more_bits.or(Some(value.numbers().one()?)),
            "VarData" => {
                // As the memory of the device has it, so the lowest byte comes first. Version 3 has eight of them.
                let mut bytes = [0; 8];
                let mut places = bytes.iter_mut();
                for byte in value.bytes() {
                    *places.next().ok_or(value.error(Fault::TooMany))? = byte?;
                }
                self.more_data = self.more_data.or(Some(u64::from_le_bytes(bytes)));
            }
            _ => {}
        }
        Ok(())
    }

    /// What was in the file, once all of it was read.
    pub fn finish(self) -> Result<Saved, Error> {
        let line = self.line;
        let missing = |key| Error { line, fault: Fault::Missing(key) };
        if let Some(error) = self.error.or(self.header.missing().map(|fault| Error { line, fault })) {
            return Err(error);
        }
        let radio = self.radio.finish(line)?;
        let named = self.named.ok_or(missing("Protocol"))?;
        let (bits, bits_line) = self.bits.ok_or(missing("Bit"))?;
        let other_length = Error { line: bits_line, fault: Fault::OutOfRange };
        let bits = u8::try_from(bits).map_err(|_| other_length)?;
        let data = self.data.ok_or(missing("Data"))?;
        let heard = match named {
            Named::Weather(sensor) if sensor.bits().contains(&bits) => {
                let more = self.more_bits.zip(self.more_data).map(|(bits, data)| More { bits, data });
                let mut reading = Reading::of(sensor, bits, data, more);
                if sensor == Sensor::EmosE601x {
                    reading.id = self.id.unwrap_or(reading.id);
                }
                if sensor == Sensor::LacrosseTx {
                    let humidity = self.humidity.and_then(|percent| u8::try_from(percent).ok());
                    reading.temperature = reading.temperature.or(self.temperature);
                    reading.humidity = reading.humidity.or(humidity.filter(|percent| *percent <= 100));
                }
                Heard::Weather(reading)
            }
            Named::Tire(sensor) if sensor.bits() == bits => Heard::Tire(Tire { sensor, data }),
            _ => return Err(other_length),
        };
        Ok(Saved { radio, heard, time: self.time.ok_or(missing("Ts"))? })
    }
}

impl Default for SavedReader {
    fn default() -> Self {
        Self::new()
    }
}

impl Saved {
    /// All of a file, which both apps for these sensors open.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        let (kind, name, id, bits, data) = match &self.heard {
            Heard::Weather(reading) => (WEATHER_FILE, reading.sensor.name(), reading.id, reading.bits, reading.data),
            Heard::Tire(tire) => (TIRE_FILE, tire.sensor.name(), tire.id(), tire.sensor.bits(), tire.data),
        };
        let message = [
            Line::Field("Protocol", Data::Text(name)),
            Line::Field("Id", Data::Number(id)),
            Line::Field("Bit", Data::Number(bits.into())),
            Line::Field("Data", Data::EightBytes(data.to_be_bytes())),
        ];
        let values = match &self.heard {
            Heard::Weather(reading) => weather_values(reading, self.time),
            Heard::Tire(tire) => tire_values(tire, self.time),
        };
        self.radio.settings(kind).chain(message).chain(values.into_iter().flatten())
    }
}

const MOST_VALUES: usize = 8;

fn weather_values(reading: &Reading, time: u32) -> [Option<Line<'static>>; MOST_VALUES] {
    let battery = match reading.battery {
        None => NONE,
        Some(Battery::Fine) => 0,
        Some(Battery::Low) => 1,
    };
    let (more_bits, more_data) = reading.more.map_or((0, 0), |more| (more.bits, more.data));
    let more = match reading.sensor {
        Sensor::Oregon2 => Some(Data::FourBytes((more_data as u32).to_le_bytes())),
        Sensor::Oregon3 => Some(Data::EightBytes(more_data.to_le_bytes())),
        _ => None,
    };
    [
        Some(Line::Field("Batt", Data::Number(battery))),
        Some(Line::Field("Hum", Data::Number(reading.humidity.map_or(NONE, u32::from)))),
        Some(Line::Field("Ts", Data::Number(time))),
        Some(Line::Field("Ch", Data::Number(reading.channel.map_or(NONE, u32::from)))),
        Some(Line::Field("Btn", Data::Number(reading.is_pressed.map_or(NONE, u32::from)))),
        Some(Line::Field("Temp", temperature(reading.temperature))),
        more.map(|_| Line::Field("VarBits", Data::Number(more_bits.into()))),
        more.map(|more| Line::Field("VarData", more)),
    ]
}

fn tire_values(tire: &Tire, time: u32) -> [Option<Line<'static>>; MOST_VALUES] {
    [
        Some(Line::Field("Batt", Data::Number(NONE))),
        Some(Line::Field("Pressure", Data::Decimal(Some(tire.pressure().decimal())))),
        Some(Line::Field("Ts", Data::Number(time))),
        Some(Line::Field("Temp", temperature(Some(tire.temperature())))),
        None,
        None,
        None,
        None,
    ]
}

fn temperature(temperature: Option<Temperature>) -> Data<'static> {
    Data::Decimal(Some(temperature.map_or(NO_TEMPERATURE, Temperature::decimal)))
}
