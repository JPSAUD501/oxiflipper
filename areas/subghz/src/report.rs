// SPDX-License-Identifier: GPL-3.0-only

//! What is heard that is no remote: a weather sensor, a tire and a page. None of it is ever sent from here.

use core::num::NonZeroI16;

use oxiflipper_design::Line;
use oxiflipper_files::Decimal;
use oxiflipper_pocsag::{self as pocsag, Call};
use oxiflipper_ports::codes::{Debounce, Preset, Protocol};
use oxiflipper_signal::{Decoder as _, Pulse};
use oxiflipper_storage::Stamp;
use oxiflipper_weather::{self as weather, FromSensor as _, Reading, Sensor, Temperature, Tire, TireReceiver};

use crate::{Hearing, Modulation, Options, Repeats};

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a text in")]
pub enum Report {
    Weather(Reading),
    Tire(Tire),
    Page(Page),
}

/// A page as a person reads it, in the alphabet that is usual for its function.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// It is also cut when the text has more letters than there is room for.
    pub call: Call,
    /// A character that nobody sees, such as the end of a line, is a space in it.
    pub text: Line,
    /// Some of its letters may be others.
    pub is_damaged: bool,
}

/// Which of them somebody wants to hear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reports {
    pub weather: bool,
    pub tires: bool,
    pub pages: bool,
}

impl Reports {
    pub const ALL: Self = Self { weather: true, tires: true, pages: true };
    pub const NONE: Self = Self { weather: false, tires: false, pages: false };

    pub(crate) const fn of(options: &Options) -> Self {
        Self { weather: !options.ignore_weather, tires: !options.ignore_tires, pages: true }
    }
}

impl Page {
    pub(crate) fn of(page: &pocsag::Heard) -> Self {
        let page = page.page();
        let mut call = page.call;
        let mut text = Line::default();
        let letters = call.function.alphabet().map(|alphabet| page.text(alphabet));
        for letter in letters.into_iter().flatten() {
            if !text.push(if letter.is_control() { ' ' } else { letter }) {
                call.is_cut = true;
                break;
            }
        }
        Self { call, text: Line::of(text.as_str().trim_end()), is_damaged: page.damaged() > 0 }
    }
}

impl Report {
    /// The name of its kind, in files and for a program.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Weather(reading) => reading.sensor.name(),
            Self::Tire(tire) => tire.sensor.name(),
            Self::Page(_) => "POCSAG",
        }
    }

    /// Whether both are from one sensor, or are one page that was sent twice.
    pub(crate) fn is_from_same(&self, other: &Self, repeats: Repeats) -> bool {
        match (self, other) {
            // The list has what a sensor says now, so an older reading is never a row of its own.
            (Self::Weather(one), Self::Weather(other)) => one.is_from_same_sensor(other),
            (Self::Tire(one), Self::Tire(other)) => one.is_from_same_sensor(other),
            (Self::Page(one), Self::Page(other)) => {
                let who = |page: &Page| (page.call.address, page.call.function);
                repeats == Repeats::OneRow && who(one) == who(other) && one.text == other.text
            }
            _ => false,
        }
    }

    /// This one, with what an earlier one of the same sensor said and this one does not.
    pub(crate) fn after(self, earlier: &Self) -> Self {
        match (self, earlier) {
            (Self::Weather(now), Self::Weather(earlier)) => Self::Weather(now.after(*earlier)),
            (now, _) => now,
        }
    }

    /// What tells it from the one before it, because a sensor says each thing several times in a row.
    fn mark(&self) -> u64 {
        match self {
            Self::Weather(reading) => reading.data ^ (reading.sensor as u64) << 56,
            Self::Tire(tire) => tire.data,
            Self::Page(page) => {
                let from = u64::from(page.call.address) << 2 | page.call.function as u64;
                page.text.as_str().bytes().fold(from, |mark, byte| mark.rotate_left(7) ^ u64::from(byte))
            }
        }
    }

    pub(crate) fn gist(&self) -> Gist {
        match self {
            Self::Weather(Reading { sensor, temperature, humidity, .. }) => {
                Gist::Weather { sensor: *sensor, celsius: temperature.map(Celsius::of), humidity: *humidity }
            }
            // The highest pressure that a sensor can say is 6375 mbar.
            Self::Tire(tire) => Gist::Tire {
                millibars: (tire.pressure().pascals() / 100) as u16,
                celsius: Celsius::of(tire.temperature()),
            },
            Self::Page(page) => {
                let [low, middle, high, _] = page.call.address.to_le_bytes();
                Gist::Page { address: [low, middle, high] }
            }
        }
    }
}

/// What a row of a list says of a signal, which is all that a screen has of it. There may be a hundred, so it is small.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gist {
    Remote {
        protocol: Protocol,
        /// What tells it from the others of its kind: the last four digits of its serial or of its code.
        tail: u16,
    },
    /// Bits that no protocol knows, with the first four digits.
    Unknown {
        tail: u16,
    },
    Weather {
        sensor: Sensor,
        celsius: Option<Celsius>,
        humidity: Option<u8>,
    },
    Tire {
        millibars: u16,
        celsius: Celsius,
    },
    Page {
        /// It has 21 bits, the lowest ones first.
        address: [u8; 3],
    },
}

/// A temperature in hundredths of a degree. The lowest number that would fit is colder than anything can be, so that one
/// is free for none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Celsius(NonZeroI16);

impl Celsius {
    pub const fn new(hundredths: i16) -> Self {
        match NonZeroI16::new(hundredths ^ i16::MIN) {
            Some(number) => Self(number),
            None => Self(NonZeroI16::MIN),
        }
    }

    pub const fn hundredths(self) -> i16 {
        self.0.get() ^ i16::MIN
    }

    /// What is hotter than the number can say, which only a file has, is as hot as it can.
    pub(crate) fn of(temperature: Temperature) -> Self {
        let Decimal(millionths) = temperature.decimal();
        let half = if millionths < 0 { -5_000 } else { 5_000 };
        Self::new(i16::try_from((millionths + half) / 10_000).unwrap_or(i16::MAX))
    }
}

/// Hears sensors and pages beside the [`Hearing`] of the remotes. A modulation only has the receivers whose signals it
/// lets through: weather and tires come in AM, and pages in FM.
#[derive(Default)]
pub(crate) struct Senses {
    debounce: Debounce,
    ears: Ears,
    /// The last report, and when it came again, in milliseconds.
    last: Option<(u64, u64)>,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put a receiver in")]
#[derive(Default)]
enum Ears {
    #[default]
    None,
    Amplitude {
        weather: Option<weather::Receiver>,
        tires: Option<TireReceiver>,
    },
    Frequency(pocsag::Receiver),
}

impl Ears {
    fn hear(&mut self, pulse: Pulse) -> Option<Report> {
        match self {
            Self::None => None,
            Self::Amplitude { weather, tires } => {
                let tire = tires.as_mut().and_then(|tires| tires.feed(pulse)).map(Report::Tire);
                let reading = weather.as_mut().and_then(|weather| weather.feed(pulse)).map(Report::Weather);
                // A tire has a sum of eight bits, and some of the others have none.
                tire.or(reading)
            }
            Self::Frequency(pages) => pages.feed(pulse).map(|page| Report::Page(Page::of(&page))),
        }
    }

    fn silence(&mut self) -> Option<Report> {
        match self {
            Self::None => None,
            Self::Amplitude { weather, tires } => {
                // No message of a tire is over only now.
                tires.iter_mut().for_each(TireReceiver::reset);
                weather.as_mut().and_then(weather::Receiver::silence).map(Report::Weather)
            }
            Self::Frequency(pages) => pages.silence().map(|page| Report::Page(Page::of(&page))),
        }
    }

    fn reset(&mut self) {
        match self {
            Self::None => {}
            Self::Amplitude { weather, tires } => {
                weather.iter_mut().for_each(weather::Receiver::reset);
                tires.iter_mut().for_each(TireReceiver::reset);
            }
            Self::Frequency(pages) => pages.reset(),
        }
    }
}

impl Senses {
    pub fn new(preset: &Preset, wanted: Reports) -> Self {
        // The kind of modulation is in MDMCFG2, where 3 is on and off (datasheet of the CC1101).
        let is_amplitude = preset.registers().pairs().any(|(register, value)| register == 0x12 && value & 0x70 == 0x30);
        let ears = match Modulation::of(preset) {
            _ if is_amplitude && (wanted.weather || wanted.tires) => Ears::Amplitude {
                weather: wanted.weather.then(weather::Receiver::new),
                tires: wanted.tires.then(TireReceiver::new),
            },
            Some(Modulation::Fm95 | Modulation::Pagers) if wanted.pages => Ears::Frequency(pocsag::Receiver::new()),
            _ => Ears::None,
        };
        Self { debounce: Debounce::default(), ears, last: None }
    }

    pub fn hear(&mut self, pulse: Pulse, now: u64) -> Option<Report> {
        if let Ears::None = self.ears {
            return None;
        }
        let pulse = self.debounce.feed(pulse)?;
        self.ears.hear(pulse).filter(|report| self.is_new(report, now))
    }

    /// Nothing came for [`SILENCE`](oxiflipper_ports::codes::SILENCE).
    pub fn silence(&mut self, now: u64) -> Option<Report> {
        let last = self.debounce.silence().and_then(|pulse| self.ears.hear(pulse));
        last.or_else(|| self.ears.silence()).filter(|report| self.is_new(report, now))
    }

    /// Some of it was lost, or the radio is somewhere else now.
    pub fn reset(&mut self) {
        self.debounce = Debounce::default();
        self.ears.reset();
    }

    fn is_new(&mut self, report: &Report, now: u64) -> bool {
        let mark = report.mark();
        let last = self.last.replace((mark, now));
        last.is_none_or(|(last, when)| last != mark || now.saturating_sub(when) >= Hearing::HELD)
    }
}

/// How many days there are from the first of March of the year 0 to the first of January of 1970, in the calendar that
/// we have now. The two functions below are `days_from_civil` and its way back, by Howard Hinnant.
const DAYS_TO_1970: u32 = 719_468;

/// In seconds since 1970, as the files of sensors have a moment, on the clock of the device.
pub(crate) fn seconds_of(when: Stamp) -> u32 {
    let (year, month) = match (u32::from(when.year), u32::from(when.month)) {
        (year, month @ ..=2) => (year - 1, month + 9),
        (year, month) => (year, month - 3),
    };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + u32::from(when.day);
    let hours = days.saturating_sub(DAYS_TO_1970 + 1) * 24 + u32::from(when.hour);
    // The number ends in 2106.
    hours.saturating_mul(3_600).saturating_add(u32::from(when.minute) * 60 + u32::from(when.second))
}

/// The moment of such a number.
pub(crate) fn stamp_of(seconds: u32) -> Stamp {
    let days = seconds / 86_400 + DAYS_TO_1970;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (next, month) = if month < 10 { (0, month + 3) } else { (1, month - 9) };
    Stamp {
        year: (400 * era + year + next) as u16,
        month: month as u8,
        day: day as u8,
        hour: (seconds / 3_600 % 24) as u8,
        minute: (seconds / 60 % 60) as u8,
        second: (seconds % 60) as u8,
    }
}
