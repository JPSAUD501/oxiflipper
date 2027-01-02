// SPDX-License-Identifier: GPL-3.0-only

//! What the device knows about itself, and the line at the top that says it.

use oxiflipper_design::{Battery, Ground, Line, Status, Text};

use crate::{
    beside::Marks,
    settings::Settings,
    words::{Both, Language},
};

/// Whoever has the clock and the battery fills it in, and what nobody knows is left as it comes.
#[derive(Clone, Default)]
pub struct Condition {
    /// Without the seconds, as the person wants it: "14:32", or "~14:32" when the clock is not exact. Empty while it was
    /// never set.
    pub time: Text<8>,
    pub seconds: u8,
    /// For a clock of 12 hours.
    pub half: Option<Half>,
    pub date: Option<Date>,
    /// From 0 to 100. There is none when the battery does not answer.
    pub battery: Option<u8>,
    /// How much it still holds of what it held when it was new, from 0 to 100.
    pub battery_health: Option<u8>,
    pub charging: bool,
    /// It holds much less than when it was new, by the limit of the gauge.
    pub is_battery_tired: bool,
    /// Power comes from outside, also when nothing charges.
    pub has_cable: bool,
    /// The person chose that it never charges to its end.
    pub is_limited: bool,
    /// A phone or a computer is connected by Bluetooth.
    pub is_connected: bool,
    pub programs: Programs,
    /// Seconds since 1970, by the clock of the person. 0 while it was never set.
    pub clock: u64,
    /// What this Flipper is called.
    pub name: Text<32>,
    /// Of the memory that an app gets, in bytes. There is none while nobody counts it.
    pub free_memory: Option<u32>,
    /// Whether the files that came with this version are on the card. There is none without a card, and until somebody
    /// looked.
    pub has_our_files: Option<bool>,
}

/// The programs that are connected in another way, and what they see. Whoever has the link fills it in.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Programs {
    pub by_cable: bool,
    /// On a module that is on the header.
    pub by_module: bool,
    /// One gets the picture of the display, whichever way it is connected.
    pub is_watching: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Half {
    Morning,
    Afternoon,
}

impl Half {
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Morning => "AM",
            Self::Afternoon => "PM",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Date {
    /// From 0, which is Sunday, to 6.
    pub weekday: u8,
    pub day: u8,
    /// From 1 to 12.
    pub month: u8,
}

crate::words! {
    /// The days of the week, and after them the months.
    enum Called {
        SUNDAY = Both("Sunday", "Domingo"),
        MONDAY = Both("Monday", "Segunda"),
        TUESDAY = Both("Tuesday", "Terça"),
        WEDNESDAY = Both("Wednesday", "Quarta"),
        THURSDAY = Both("Thursday", "Quinta"),
        FRIDAY = Both("Friday", "Sexta"),
        SATURDAY = Both("Saturday", "Sábado"),
        JANUARY = Both("January", "janeiro"),
        FEBRUARY = Both("February", "fevereiro"),
        MARCH = Both("March", "março"),
        APRIL = Both("April", "abril"),
        MAY = Both("May", "maio"),
        JUNE = Both("June", "junho"),
        JULY = Both("July", "julho"),
        AUGUST = Both("August", "agosto"),
        SEPTEMBER = Both("September", "setembro"),
        OCTOBER = Both("October", "outubro"),
        NOVEMBER = Both("November", "novembro"),
        DECEMBER = Both("December", "dezembro"),
    }
}

const DAYS: [Called; 7] = [SUNDAY, MONDAY, TUESDAY, WEDNESDAY, THURSDAY, FRIDAY, SATURDAY];
const MONTHS: [Called; 12] =
    [JANUARY, FEBRUARY, MARCH, APRIL, MAY, JUNE, JULY, AUGUST, SEPTEMBER, OCTOBER, NOVEMBER, DECEMBER];

impl Date {
    /// "Friday, 25 December". Where it takes two lines, the month is whole on the second one.
    pub fn say(&self, language: Language) -> Line {
        let (weekday, month) = (usize::from(self.weekday), usize::from(self.month).wrapping_sub(1));
        let (Some(weekday), Some(month)) = (DAYS.get(weekday), MONTHS.get(month)) else { return Line::default() };
        let (weekday, month, day) = (weekday.of(language), month.of(language), self.day);
        match language {
            Language::English => Line::from_format(format_args!("{weekday}, {day} {month}")),
            Language::Portuguese => Line::from_format(format_args!("{weekday}, {day} de\u{a0}{month}")),
        }
    }
}

impl Condition {
    /// The time with its half of the day beside it, for a screen that is about it.
    pub fn half(&self) -> &'static str {
        self.half.map_or("", Half::words)
    }

    pub fn status<'a>(&'a self, settings: &Settings, marks: &'a Marks) -> Status<'a> {
        let line = &settings.line;
        let battery = Battery {
            charge: self.battery,
            is_charging: self.charging,
            is_limited: self.is_limited,
            gauge: line.battery,
        };
        let ground = match (line.dark_band, line.frame) {
            (true, _) => Ground::Dark,
            (false, true) => Ground::Framed,
            (false, false) => Ground::Plain,
        };
        let time = if line.clock { self.time.as_str() } else { "" };
        Status { time, battery, marks: marks.all(), ground, strength: None }
    }
}
