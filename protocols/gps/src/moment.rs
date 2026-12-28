// SPDX-License-Identifier: GPL-3.0-only

use crate::sentence::{RMC, are_digits, fields, sound, time, whole};
use crate::{Report, Time};

/// A day that the calendar has, from 1970 to 2105.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

/// A day and a time of it in UTC, as the satellites say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub date: Date,
    pub time: Time,
}

/// How many days of the year are over when a month begins, without the 29th of February.
const BEFORE: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        let last = match month {
            4 | 6 | 9 | 11 => 30,
            2 if is_leap(year) => 29,
            2 => 28,
            1..=12 => 31,
            _ => return None,
        };
        let is_day = (1970..=2105).contains(&year) && (1..=last).contains(&day);
        is_day.then_some(Self { year, month, day })
    }

    /// A year of two digits is one from 1980 to 2079, as in Momentum. Before that, no satellite said the time.
    pub(crate) fn of_receiver(year: u16, month: u8, day: u8) -> Option<Self> {
        let year = match year {
            0..80 => 2000 + year,
            80..100 => 1900 + year,
            _ => year,
        };
        Self::new(year, month, day)
    }

    pub const fn year(self) -> u16 {
        self.year
    }

    pub const fn month(self) -> u8 {
        self.month
    }

    pub const fn day(self) -> u8 {
        self.day
    }

    /// How many days went by since 1970 began.
    fn days(self) -> u32 {
        let years = u32::from(self.year) - 1970;
        // 1972 was the first leap year, and 2100 is not one.
        let leap_days = (years + 1) / 4 - u32::from(self.year > 2100);
        let is_later = is_leap(self.year) && self.month > 2;
        let before = BEFORE.get(usize::from(self.month) - 1).copied().unwrap_or(0);
        365 * years + leap_days + u32::from(before) + u32::from(is_later) + u32::from(self.day) - 1
    }
}

impl Moment {
    /// Reads the date and the time in one line, so that they belong together at midnight too. An RMC and a ZDA have both.
    pub fn read(line: &[u8]) -> Option<Self> {
        if let Some(Report::Clock(clock)) = Report::read(line) {
            return clock.moment;
        }
        let body = sound(line)?;
        if body.get(2..5)? != b"RMC" {
            return None;
        }
        let field = fields(body, RMC, RMC.len())?;
        let two = |place| field(8).get(place..place + 2);
        Self::of([two(4)?, two(2)?, two(0)?], field(0))
    }

    /// Year, month and day, and then the time, as the fields of a line have them.
    pub(crate) fn of(date: [&[u8]; 3], clock: &[u8]) -> Option<Self> {
        let number = |digits| if are_digits(digits) { whole(digits) } else { None };
        let [year, month, day] = date.map(number);
        let date = Date::of_receiver(year?.try_into().ok()?, month?.try_into().ok()?, day?.try_into().ok()?)?;
        Some(Self { date, time: time(clock)? })
    }

    /// Since 1970 began in UTC, as computers count it: the second that is put in now and then counts as the next one.
    pub fn seconds(self) -> u32 {
        let Time { hour, minute, second } = self.time;
        self.date.days() * 86_400 + u32::from(hour) * 3_600 + u32::from(minute) * 60 + u32::from(second)
    }
}

fn is_leap(year: u16) -> bool {
    year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400)
}
