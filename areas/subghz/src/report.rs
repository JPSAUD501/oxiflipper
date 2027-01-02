// SPDX-License-Identifier: GPL-3.0-only

//! What is heard that is no remote: a weather sensor, a tire and a page. None of it is ever sent from here.

use core::num::NonZeroI16;

use oxiflipper_design::Line;
use oxiflipper_files::Decimal;
use oxiflipper_ports::codes::{Debounce, Preset, Protocol};
use oxiflipper_ports::ears::pages::{self, Call};
use oxiflipper_ports::ears::weather::{FromSensor as _, Reading, Sensor, Temperature, Tire};
use oxiflipper_ports::ears::{Ears, Said, Wanted};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::Stays;

use crate::{Hearing, Modulation, Options, Repeats};

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a text in")]
pub enum Report {
    Weather(Reading),
    Tire(Tire),
    Page(Page),
}

/// A page as a person reads it, in the alphabet that is usual for its function.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Page {
    /// It is also cut when the text has more letters than there is room for.
    pub call: Call,
    /// A character that nobody sees, such as the end of a line, is a space in it.
    pub text: Line,
    /// Some of its letters may be others.
    pub is_damaged: bool,
}

/// Which of them somebody wants to hear.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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

/// Makes a reading out of its message and what is beside that, as [`Reading::again`].
pub type Again = fn(Sensor, u8, u64, u64) -> Reading;

/// Ears that can also say what a reading was that they gave before. The list keeps only the message of each, and what
/// tells the numbers of thirty sensors out of one is with the receivers already, in the firmware and in no part.
pub trait Remembers: Ears {
    fn again(&self) -> Again;
}

impl<T: Ears> Remembers for T {
    fn again(&self) -> Again {
        Reading::again
    }
}

impl Page {
    pub(crate) fn of(page: &pages::Heard) -> Self {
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
        Self { call, text: Line::of(text.as_str().trim_ascii_end()), is_damaged: page.damaged() > 0 }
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

    /// What its sensor sent, as it came. A page has a text instead.
    pub(crate) const fn data(&self) -> Option<u64> {
        match self {
            Self::Weather(reading) => Some(reading.data),
            Self::Tire(tire) => Some(tire.data),
            Self::Page(_) => None,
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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

/// Hears sensors and pages beside the [`Hearing`] of the remotes. A modulation only lets some of them through: weather
/// and tires come in AM, and pages in FM.
#[derive(Default)]
pub(crate) struct Senses<'e> {
    debounce: Debounce,
    /// None if nothing of it is wanted or can come.
    ears: Option<&'e mut dyn Ears>,
    /// The last report, and when it came again, in milliseconds.
    last: Option<(u64, u64)>,
}

impl<'e> Senses<'e> {
    pub fn new(ears: &'e mut dyn Ears, preset: &Preset, wanted: Reports) -> Self {
        // The kind of modulation is in MDMCFG2, where 3 is on and off (datasheet of the CC1101).
        let is_amplitude = preset.registers().pairs().any(|(register, value)| register == 0x12 && value & 0x70 == 0x30);
        let wanted = match Modulation::of(preset) {
            _ if is_amplitude && (wanted.weather || wanted.tires) => {
                Wanted::Amplitude { weather: wanted.weather, tires: wanted.tires }
            }
            Some(Modulation::Fm95 | Modulation::Pagers) if wanted.pages => Wanted::Frequency,
            _ => return Self::default(),
        };
        ears.listen_for(wanted);
        Self { ears: Some(ears), ..Self::default() }
    }

    pub fn hear(&mut self, pulse: Pulse, now: u64) -> Option<Report> {
        let ears = self.ears.as_mut()?;
        let said = ears.hear(self.debounce.feed(pulse)?)?;
        self.news(said, now)
    }

    /// Nothing came for [`SILENCE`](oxiflipper_ports::codes::SILENCE).
    pub fn silence(&mut self, now: u64) -> Option<Report> {
        let ears = self.ears.as_mut()?;
        let last = self.debounce.silence().and_then(|pulse| ears.hear(pulse));
        let said = last.or_else(|| ears.silence())?;
        self.news(said, now)
    }

    /// Some of it was lost, or the radio is somewhere else now.
    pub fn reset(&mut self) {
        self.debounce = Debounce::default();
        if let Some(ears) = &mut self.ears {
            ears.reset();
        }
    }

    /// None if it is what was said a moment ago.
    fn news(&mut self, said: Said, now: u64) -> Option<Report> {
        let report = match said {
            Said::Weather(reading) => Report::Weather(reading),
            Said::Tire(tire) => Report::Tire(tire),
            Said::Page(page) => Report::Page(Page::of(&page)),
        };
        let mark = report.mark();
        let last = self.last.replace((mark, now));
        let is_new = last.is_none_or(|(last, when)| last != mark || now.saturating_sub(when) >= Hearing::HELD);
        is_new.then_some(report)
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
