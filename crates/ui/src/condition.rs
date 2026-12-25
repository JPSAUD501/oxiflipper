// SPDX-License-Identifier: GPL-3.0-only

//! What the device knows about itself, and the line at the top that says it.

use oxiflipper_design::{Battery, Ground, Line, Mark, Status, Text};

use crate::{
    settings::Settings,
    words::{Both, Language},
};

/// Whoever has the clock, the battery and the card fills it in, and what nobody knows is left as it comes.
#[derive(Clone, Default)]
pub struct Condition {
    /// Without the seconds, as the person wants it: "14:32". Empty while the clock was never set.
    pub time: Text<8>,
    pub seconds: u8,
    /// For a clock of 12 hours.
    pub half: Option<Half>,
    pub date: Option<Date>,
    /// From 0 to 100. There is none when the battery does not answer.
    pub battery: Option<u8>,
    pub charging: bool,
    /// Power comes from outside, also when nothing charges.
    pub has_cable: bool,
    /// The person chose that it never charges to its end.
    pub is_limited: bool,
    pub card: SdCard,
    /// A phone or a computer is connected by Bluetooth.
    pub is_connected: bool,
    /// Seconds since 1970, by the clock of the person. 0 while it was never set.
    pub clock: u64,
    /// What this Flipper is called.
    pub name: Text<32>,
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

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum SdCard {
    /// It is there, or nobody said yet, which is no news.
    #[default]
    Usual,
    /// There is none that can be used.
    Missing,
    /// It is not to be taken out.
    Reading,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Date {
    /// From 0, which is Sunday, to 6.
    pub weekday: u8,
    pub day: u8,
    /// From 1 to 12.
    pub month: u8,
}

const DAYS: [Both; 7] = [
    Both("Sunday", "Domingo"),
    Both("Monday", "Segunda"),
    Both("Tuesday", "Terça"),
    Both("Wednesday", "Quarta"),
    Both("Thursday", "Quinta"),
    Both("Friday", "Sexta"),
    Both("Saturday", "Sábado"),
];
const MONTHS: [Both; 12] = [
    Both("January", "janeiro"),
    Both("February", "fevereiro"),
    Both("March", "março"),
    Both("April", "abril"),
    Both("May", "maio"),
    Both("June", "junho"),
    Both("July", "julho"),
    Both("August", "agosto"),
    Both("September", "setembro"),
    Both("October", "outubro"),
    Both("November", "novembro"),
    Both("December", "dezembro"),
];

impl Date {
    /// "Friday, 25 December".
    pub fn say(&self, language: Language) -> Line {
        let (weekday, month) = (usize::from(self.weekday), usize::from(self.month).wrapping_sub(1));
        let (Some(weekday), Some(month)) = (DAYS.get(weekday), MONTHS.get(month)) else { return Line::default() };
        let (weekday, month, day) = (weekday.of(language), month.of(language), self.day);
        match language {
            Language::English => Line::from_format(format_args!("{weekday}, {day} {month}")),
            Language::Portuguese => Line::from_format(format_args!("{weekday}, {day} de {month}")),
        }
    }
}

/// The marks of the line, those that matter most first.
#[derive(Clone, Copy)]
pub struct Marks {
    marks: [Mark; Mark::ALL.len()],
    count: usize,
}

impl Condition {
    /// The time with its half of the day beside it, for a screen that is about it.
    pub fn half(&self) -> &'static str {
        self.half.map_or("", Half::words)
    }

    /// The marks of a screen that is not the lock.
    pub fn marks(&self, settings: &Settings) -> Marks {
        self.marks_with(settings, false, false)
    }

    pub(crate) fn marks_with(&self, settings: &Settings, is_locked: bool, is_waiting: bool) -> Marks {
        let shows = settings.line.marks;
        let has = |mark: &Mark| match mark {
            Mark::Waiting => is_waiting,
            // Whoever holds it has to know that a cable can use it, whatever the line is to show.
            Mark::OpenWhileLocked => is_locked && (settings.lock.usb || settings.lock.bluetooth),
            Mark::Locked => shows && is_locked,
            Mark::NoCard => shows && self.card == SdCard::Missing,
            Mark::Silent => shows && settings.sound == Some(false),
            Mark::Connected => shows && self.is_connected,
            Mark::Reading => shows && self.card == SdCard::Reading,
        };
        let mut marks = Marks { marks: Mark::ALL, count: 0 };
        for mark in Mark::ALL.into_iter().filter(has) {
            marks.marks[marks.count] = mark;
            marks.count += 1;
        }
        marks
    }

    pub fn status<'a>(&'a self, settings: &Settings, marks: &'a Marks) -> Status<'a> {
        let line = &settings.line;
        let battery = Battery {
            charge: self.battery,
            is_charging: self.charging,
            is_limited: self.is_limited,
            gauge: line.battery,
        };
        let ground = match (line.band, line.frame) {
            (true, _) => Ground::Dark,
            (false, true) => Ground::Framed,
            (false, false) => Ground::Plain,
        };
        let time = if line.clock { self.time.as_str() } else { "" };
        Status { time, battery, marks: &marks.marks[..marks.count], ground }
    }
}
