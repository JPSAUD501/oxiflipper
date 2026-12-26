// SPDX-License-Identifier: GPL-3.0-only

//! The INA209, INA219, INA226 and INA228, which measure a voltage, and a current by the voltage over a small resistor.
//!
//! The registers are from the datasheets of Texas Instruments: SBOS403 (INA209), SBOS448 (INA219), SBOS547 (INA226) and
//! SBOSA20 (INA228). What each precision means and the files are those of the INA Meter of Momentum, by cepetr. It has
//! a driver for the INA209 and does not offer it.

use core::fmt::{self, Display};
use core::ops::RangeInclusive;
use core::str;

use oxiflipper_files::Decimal;

use crate::{Chip, Failed, Step};

/// What the two address pins can give. A file may still name another one.
pub const ADDRESSES: RangeInclusive<u8> = 0x40..=0x4F;

const POLL: u32 = 5_000;
const LOOK_AGAIN: u32 = 100_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    Ina209,
    Ina219,
    Ina226,
    Ina228,
}

/// How long each conversion takes, and so how little noise it has. Only the INA226 and the INA228 can choose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Precision {
    Low,
    Medium,
    High,
    Max,
}

/// How many conversions make one reading. Only the INA226 and the INA228 can choose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Averaging {
    Medium,
    Max,
}

/// The resistor that the current goes through. Never nothing.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Shunt {
    micro_ohms: u32,
}

/// What the person chose. It is the file `config.ini` of the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub blinks: bool,
    pub model: Model,
    pub address: u8,
    pub shunt: Shunt,
    /// The one that takes its place while Down is held.
    pub other_shunt: Shunt,
    pub voltage: Precision,
    pub current: Precision,
    pub averaging: Averaging,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    /// The voltage over the resistor, in 10^-12 V.
    pub shunt_picovolts: i64,
    /// The voltage of the bus, in 10^-9 V.
    pub bus_nanovolts: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fact {
    Reading(Reading),
    /// Nobody answers at the address.
    Missing,
    /// Somebody answers, and it is not this model.
    OtherChip,
}

pub struct Ina {
    model: Model,
    address: u8,
    config: u16,
    at: At,
    shunt: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// The registers that say which chip it is, one after the other.
    Identity(usize),
    Range,
    Config,
    Ready,
    Shunt,
    Bus,
    Check(Reading),
    Clear(u8),
    Rest(u32),
    Again,
}

/// Where each model keeps what is read here.
struct Registers {
    /// A register and what it has to hold.
    identity: &'static [(u8, u16)],
    config: u8,
    /// The bits of it that come back as they were written.
    config_mask: u16,
    /// The register that says that a reading is there, and its bit.
    ready: (u8, u16),
    shunt: u8,
    bus: u8,
    /// How many bytes the two have. Of three, the lowest four bits are nothing.
    width: usize,
    /// The register that has to be read before the bit speaks of the next reading.
    clear: Option<u8>,
}

const TEXAS: u16 = 0x5449;

impl Model {
    pub const ALL: [Self; 4] = [Self::Ina209, Self::Ina219, Self::Ina226, Self::Ina228];

    /// The name, which is also what the file has.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ina209 => "INA209",
            Self::Ina219 => "INA219",
            Self::Ina226 => "INA226",
            Self::Ina228 => "INA228",
        }
    }

    /// Whether [`Precision`] and [`Averaging`] change anything.
    pub const fn has_precision(self) -> bool {
        matches!(self, Self::Ina226 | Self::Ina228)
    }

    const fn registers(self) -> &'static Registers {
        match self {
            Self::Ina209 => &Registers {
                identity: &[],
                config: 0x00,
                config_mask: 0x3FFF,
                ready: (0x01, 0x0020),
                shunt: 0x03,
                bus: 0x04,
                width: 2,
                clear: None,
            },
            Self::Ina219 => &Registers {
                identity: &[],
                config: 0x00,
                config_mask: 0x3FFF,
                ready: (0x02, 0x0002),
                shunt: 0x01,
                bus: 0x02,
                width: 2,
                clear: Some(0x03),
            },
            Self::Ina226 => &Registers {
                identity: &[(0xFE, TEXAS), (0xFF, 0x2260)],
                config: 0x00,
                config_mask: 0x0FFF,
                ready: (0x06, 0x0008),
                shunt: 0x01,
                bus: 0x02,
                width: 2,
                clear: None,
            },
            Self::Ina228 => &Registers {
                identity: &[(0x3E, TEXAS), (0x3F, 0x2281)],
                config: 0x01,
                config_mask: 0xFFFF,
                ready: (0x0B, 0x0002),
                shunt: 0x04,
                bus: 0x05,
                width: 3,
                clear: None,
            },
        }
    }

    /// What says how to measure. All of them measure both voltages again and again.
    const fn config(self, voltage: Precision, current: Precision, averaging: Averaging) -> u16 {
        // The place of 256 and of 1024 in the list of the INA226 and the INA228.
        let averaging = match averaging {
            Averaging::Medium => 5,
            Averaging::Max => 7,
        };
        match self {
            // Up to 32 V and 320 mV, with 128 samples in each.
            Self::Ina209 | Self::Ina219 => 1 << 13 | 3 << 11 | 15 << 7 | 15 << 3 | 7,
            Self::Ina226 => averaging << 9 | voltage.code() << 6 | current.code() << 3 | 7,
            Self::Ina228 => 0x0B << 12 | voltage.code() << 9 | current.code() << 6 | averaging,
        }
    }

    const fn shunt_picovolts(self, raw: i64) -> i64 {
        match self {
            Self::Ina209 | Self::Ina219 => raw * 10_000_000,
            Self::Ina226 => raw * 2_500_000,
            Self::Ina228 => raw * 312_500,
        }
    }

    const fn bus_nanovolts(self, raw: i64) -> i64 {
        match self {
            Self::Ina209 | Self::Ina219 => (raw >> 3) * 4_000_000,
            Self::Ina226 => raw * 1_250_000,
            Self::Ina228 => raw * 1_953_125 / 10,
        }
    }
}

impl Precision {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Max];

    /// The name that the file has.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Max => "Max",
        }
    }

    /// How long one conversion takes, in microseconds. None is a model that has only one way.
    pub const fn conversion(self, model: Model) -> Option<u32> {
        match (model, self) {
            (Model::Ina209 | Model::Ina219, _) => None,
            (Model::Ina226, Self::Low) => Some(140),
            (Model::Ina226, Self::Medium) => Some(588),
            (Model::Ina226, Self::High) => Some(2116),
            (Model::Ina226, Self::Max) => Some(8244),
            (Model::Ina228, Self::Low) => Some(50),
            (Model::Ina228, Self::Medium) => Some(280),
            (Model::Ina228, Self::High) => Some(1052),
            (Model::Ina228, Self::Max) => Some(4120),
        }
    }

    /// The place of the time in the list of the datasheet, which is the same for both.
    const fn code(self) -> u16 {
        match self {
            Self::Low => 0,
            Self::Medium => 3,
            Self::High => 5,
            Self::Max => 7,
        }
    }
}

impl Averaging {
    pub const ALL: [Self; 2] = [Self::Medium, Self::Max];

    /// The name that the file has.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Medium => "Medium",
            Self::Max => "Max",
        }
    }

    pub const fn samples(self) -> u16 {
        match self {
            Self::Medium => 256,
            Self::Max => 1024,
        }
    }
}

impl Shunt {
    /// 0.1 ohm, as on the modules that are sold.
    pub const USUAL: Self = Self { micro_ohms: 100_000 };
    /// 1000 ohm.
    pub const MOST: Self = Self { micro_ohms: 1_000_000_000 };

    /// None is a resistor of nothing, by which no current can be told, or one past the limit.
    pub const fn new(micro_ohms: u32) -> Option<Self> {
        if micro_ohms == 0 || micro_ohms > Self::MOST.micro_ohms { None } else { Some(Self { micro_ohms }) }
    }

    pub const fn micro_ohms(self) -> u32 {
        self.micro_ohms
    }
}

impl Reading {
    /// The current through this resistor, in 10^-9 A.
    pub const fn nanoamperes(self, shunt: Shunt) -> i64 {
        self.shunt_picovolts * 1000 / shunt.micro_ohms as i64
    }
}

/// How far the needle of the gauge is, from 0 at a microampere to 1 at 100 A. Each step of ten is as wide.
pub fn needle(nanoamperes: i64) -> f32 {
    if nanoamperes == 0 {
        return 0.0;
    }
    let amperes = nanoamperes.unsigned_abs() as f32 * 1e-9;
    ((libm::log10f(amperes) + 6.0) / 8.0).clamp(0.0, 1.0)
}

impl Ina {
    pub const fn new(settings: &Settings) -> Self {
        let model = settings.model;
        let config = model.config(settings.voltage, settings.current, settings.averaging);
        Self { model, address: settings.address, config, at: Self::identify(model, 0), shunt: 0 }
    }

    const fn identify(model: Model, next: usize) -> At {
        if next < model.registers().identity.len() {
            At::Identity(next)
        } else if matches!(model, Model::Ina228) {
            At::Range
        } else {
            At::Config
        }
    }

    fn lose(&mut self, fact: Fact) -> Option<Fact> {
        self.at = At::Again;
        Some(fact)
    }
}

impl Chip for Ina {
    type Fact = Fact;

    fn address(&self) -> Option<u8> {
        Some(self.address)
    }

    fn step(&self) -> Step {
        let registers = self.model.registers();
        match self.at {
            At::Identity(which) => Step::ask(registers.identity[which].0, 2),
            // The wider range, up to 163.84 mV.
            At::Range => Step::write([0x00, 0, 0]),
            At::Config => {
                let [high, low] = self.config.to_be_bytes();
                Step::write([registers.config, high, low])
            }
            At::Ready => Step::ask(registers.ready.0, 2),
            At::Shunt => Step::ask(registers.shunt, registers.width),
            At::Bus => Step::ask(registers.bus, registers.width),
            At::Check(_) => Step::ask(registers.config, 2),
            At::Clear(register) => Step::ask(register, 2),
            At::Rest(time) => Step::Wait(time),
            At::Again => Step::Wait(LOOK_AGAIN),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<Fact> {
        let registers = self.model.registers();
        let Ok(bytes) = answer else { return self.lose(Fact::Missing) };
        // Both voltages in the highest bits, so that the sign is where a number has it.
        let word = match *bytes {
            [] => 0,
            [high, low] => i32::from_be_bytes([high, low, 0, 0]),
            [high, middle, low] => i32::from_be_bytes([high, middle, low, 0]),
            _ => return self.lose(Fact::Missing),
        };
        let flags = (word.cast_unsigned() >> 16) as u16;
        self.at = match self.at {
            At::Identity(which) if flags == registers.identity[which].1 => Self::identify(self.model, which + 1),
            At::Identity(_) => return self.lose(Fact::OtherChip),
            At::Range => At::Config,
            At::Config | At::Clear(_) => At::Rest(POLL),
            At::Rest(_) => At::Ready,
            At::Again => Self::identify(self.model, 0),
            At::Ready if flags & registers.ready.1 != 0 => At::Shunt,
            At::Ready => At::Rest(POLL),
            At::Shunt => {
                self.shunt = i64::from(if registers.width == 3 { word >> 12 } else { word >> 16 });
                At::Bus
            }
            At::Bus => {
                // The bus is never below zero, so in two bytes the highest bit is a part of the number.
                let bus = i64::from(if registers.width == 3 { word >> 12 } else { i32::from(flags) });
                At::Check(Reading {
                    shunt_picovolts: self.model.shunt_picovolts(self.shunt),
                    bus_nanovolts: self.model.bus_nanovolts(bus),
                })
            }
            // A chip that lost its power for a moment is back to what it does by itself, and has to be told again.
            At::Check(_) if (flags ^ self.config) & registers.config_mask != 0 => Self::identify(self.model, 0),
            At::Check(reading) => {
                self.at = registers.clear.map_or(At::Rest(POLL), At::Clear);
                return Some(Fact::Reading(reading));
            }
        };
        None
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            blinks: true,
            model: Model::Ina219,
            address: *ADDRESSES.start(),
            shunt: Shunt::USUAL,
            other_shunt: Shunt::USUAL,
            voltage: Precision::Medium,
            current: Precision::Medium,
            averaging: Averaging::Max,
        }
    }
}

impl Settings {
    /// Reads `config.ini`. What is missing or makes no sense stays as it is without a file, as in the other firmware.
    pub fn read(file: &[u8]) -> Self {
        let mut settings = Self::default();
        let mut section = "";
        for line in file.split(|byte| *byte == b'\n') {
            let Ok(line) = str::from_utf8(line).map(str::trim) else { continue };
            if line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[') {
                section = name.split(']').next().unwrap_or(name).trim();
            } else if let Some((key, value)) = line.split_once('=') {
                settings.set(section, key.trim(), value.trim());
            }
        }
        settings
    }

    fn set(&mut self, section: &str, key: &str, value: &str) {
        fn put<T>(place: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *place = value;
            }
        }
        let precision = || Precision::ALL.into_iter().find(|one| one.name() == value);
        match (section, key) {
            ("app", "ledBlinking") => put(&mut self.blinks, number(value).map(|number| number != 0)),
            ("sensor", "sensorType") => put(&mut self.model, Model::ALL.into_iter().find(|one| one.name() == value)),
            ("sensor", "i2cAddress") => {
                let address = number(value).and_then(|number| u8::try_from(number).ok());
                put(&mut self.address, address.filter(|address| *address <= 0x7F));
            }
            ("sensor", "shuntResistor") => put(&mut self.shunt, shunt(value)),
            ("sensor", "altShuntResistor") => put(&mut self.other_shunt, shunt(value)),
            ("sensor", "voltagePrecision") => put(&mut self.voltage, precision()),
            ("sensor", "currentPrecision") => put(&mut self.current, precision()),
            ("sensor", "sensorAveraging") => {
                put(&mut self.averaging, Averaging::ALL.into_iter().find(|one| one.name() == value));
            }
            _ => {}
        }
    }
}

/// The text of `config.ini`.
impl Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ohms = |shunt: Shunt| Decimal(i64::from(shunt.micro_ohms));
        writeln!(f, "[app]\nledBlinking = {}\n", u8::from(self.blinks))?;
        writeln!(f, "[sensor]\nsensorType = {}", self.model.name())?;
        writeln!(f, "i2cAddress = 0x{:02X}", self.address)?;
        writeln!(f, "shuntResistor = {}\naltShuntResistor = {}", ohms(self.shunt), ohms(self.other_shunt))?;
        writeln!(f, "voltagePrecision = {}", self.voltage.name())?;
        writeln!(f, "currentPrecision = {}", self.current.name())?;
        writeln!(f, "sensorAveraging = {}", self.averaging.name())
    }
}

/// A whole number as C reads it: in hexadecimal after 0x, and in octal after 0.
fn number(word: &str) -> Option<u32> {
    if let Some(digits) = word.strip_prefix("0x").or(word.strip_prefix("0X")) {
        u32::from_str_radix(digits, 16).ok()
    } else if word.starts_with('0') {
        u32::from_str_radix(word, 8).ok()
    } else {
        word.parse().ok()
    }
}

/// The file has ohms. Upstream starts with 100000, meant as millionths, so a file where nobody chose a resistor has a
/// value that nobody could have typed, and here it is the usual one.
fn shunt(word: &str) -> Option<Shunt> {
    let Decimal(micro_ohms) = word.parse().ok()?;
    if micro_ohms > i64::from(Shunt::MOST.micro_ohms) {
        return Some(Shunt::USUAL);
    }
    Shunt::new(u32::try_from(micro_ohms).ok()?)
}

/// When something was logged, by the clock of the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The name of the log that starts now, inside the folder `logs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LogName(pub Moment);

/// The first line of a log.
pub const LOG_HEADER: &str = "timestamp; ticks; current; voltage\n";

/// One line of a log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LogLine {
    pub moment: Moment,
    /// Milliseconds since the first line.
    pub ticks: u32,
    pub nanoamperes: i64,
    pub bus_nanovolts: i64,
}

impl Display for LogName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Moment { year, month, day, hour, minute, second } = self.0;
        write!(f, "{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}.csv")
    }
}

impl Display for LogLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Moment { year, month, day, hour, minute, second } = self.moment;
        let millionths = |nano: i64| Decimal((nano + nano.signum() * 500) / 1000);
        write!(f, "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}; {}; ", self.ticks)?;
        writeln!(f, "{}; {}", millionths(self.nanoamperes), millionths(self.bus_nanovolts))
    }
}
