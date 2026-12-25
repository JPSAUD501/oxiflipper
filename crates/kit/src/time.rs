// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;

const MINUTE: u32 = 60;
const HOUR: u32 = 60 * MINUTE;
const DAY: u32 = 24 * HOUR;

/// The clock of the device as the app was called, and how its person writes the time. An app that shows one keeps this,
/// and [`App::clock_set`](crate::App::clock_set) says when it is another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clock {
    /// What the clock on the wall of the person says. The device knows no time zone, so an app that needs UTC asks the
    /// person how far away it is.
    pub time: DateTime,
    /// How much of its second has gone by.
    pub millisecond: u16,
    pub hours: Hours,
    pub order: Order,
}

/// How a time is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hours {
    /// 14:32
    Day,
    /// 02:32 PM, with 12 or 00 for the hour after midnight. The one after noon is always 12.
    Half { midnight: u8 },
}

/// How a date is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
}

/// A day and a time of it. It is a number inside, so there is none that no calendar has, and the later one is larger.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct DateTime(u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl DateTime {
    /// Since 1970 began, by the same clock on the wall. The last one is in 2106.
    pub const fn from_seconds(seconds: u32) -> Self {
        Self(seconds)
    }

    pub const fn seconds(self) -> u32 {
        self.0
    }

    /// Year, month and day, and hour, minute and second. None is one that does not exist, or that is not from 1970 to
    /// 2105.
    pub fn new([year, month, day]: [u16; 3], [hour, minute, second]: [u8; 3]) -> Option<Self> {
        let is_date = (1970..=2105).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
        if !is_date || hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        // The years begin in March here, so that the day of a leap year is the last one. Both ways are those of
        // Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms".
        let parts = [year, month, day].map(u32::from);
        let (year, month) = if parts[1] > 2 { (parts[0], parts[1] - 3) } else { (parts[0] - 1, parts[1] + 9) };
        let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + parts[2] - 1 - TO_1970;
        let new = Self(days * DAY + u32::from(hour) * HOUR + u32::from(minute) * MINUTE + u32::from(second));
        // The 31st of a month that has none came out as a day of the next one.
        (new.date()[2] == day).then_some(new)
    }

    /// Year, month and day.
    pub const fn date(self) -> [u16; 3] {
        let days = self.0 / DAY + TO_1970;
        let (age, day_of_age) = (days / DAYS_OF_AGE, days % DAYS_OF_AGE);
        let year = (day_of_age - day_of_age / 1460 + day_of_age / 36_524 - day_of_age / (DAYS_OF_AGE - 1)) / 365;
        let day_of_year = day_of_age - (365 * year + year / 4 - year / 100);
        let month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month + 2) / 5 + 1;
        let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
        [(age * 400 + year + next) as u16, month as u16, day as u16]
    }

    /// Hour, minute and second.
    pub const fn time(self) -> [u8; 3] {
        let second = self.0 % DAY;
        [(second / HOUR) as u8, (second / MINUTE % 60) as u8, (second % 60) as u8]
    }

    pub const fn weekday(self) -> Weekday {
        // 1970 began on a Thursday.
        match (self.0 / DAY + 3) % 7 {
            0 => Weekday::Monday,
            1 => Weekday::Tuesday,
            2 => Weekday::Wednesday,
            3 => Weekday::Thursday,
            4 => Weekday::Friday,
            5 => Weekday::Saturday,
            _ => Weekday::Sunday,
        }
    }
}

/// From the first of March of the year 0.
const TO_1970: u32 = 719_468;
/// After 400 years the calendar begins again.
const DAYS_OF_AGE: u32 = 146_097;

impl Clock {
    /// The hour as this person reads it, and what comes after the time: "AM", "PM" or nothing.
    pub const fn hour(&self, time: DateTime) -> (u8, &'static str) {
        let [hour, ..] = time.time();
        match (self.hours, hour) {
            (Hours::Day, _) => (hour, ""),
            (Hours::Half { midnight }, 0) => (midnight, "AM"),
            (Hours::Half { .. }, 1..=11) => (hour, "AM"),
            (Hours::Half { .. }, 12) => (12, "PM"),
            (Hours::Half { .. }, _) => (hour - 12, "PM"),
        }
    }

    /// 14:32, or 02:32 PM.
    pub fn to_minute(&self, time: DateTime) -> Line {
        let ((hour, half), [_, minute, _]) = (self.hour(time), time.time());
        let gap = if half.is_empty() { "" } else { " " };
        Line::from_format(format_args!("{hour:02}:{minute:02}{gap}{half}"))
    }

    /// 14:32:05, or 02:32:05 PM.
    pub fn to_second(&self, time: DateTime) -> Line {
        let ((hour, half), [_, minute, second]) = (self.hour(time), time.time());
        let gap = if half.is_empty() { "" } else { " " };
        Line::from_format(format_args!("{hour:02}:{minute:02}:{second:02}{gap}{half}"))
    }

    /// 25/12/2026, 12/25/2026 or 2026/12/25.
    pub fn date(&self, time: DateTime) -> Line {
        let [year, month, day] = time.date();
        match self.order {
            Order::DayMonthYear => Line::from_format(format_args!("{day:02}/{month:02}/{year}")),
            Order::MonthDayYear => Line::from_format(format_args!("{month:02}/{day:02}/{year}")),
            Order::YearMonthDay => Line::from_format(format_args!("{year}/{month:02}/{day:02}")),
        }
    }

    /// In how many milliseconds the seconds since 1970 are the next multiple of `every`, which is at most a day: 1 is
    /// the next second, and 60 the next minute. Added to [`With::now`](crate::With::now) it is what
    /// [`App::wakes`](crate::App::wakes) wants.
    pub fn until_next(&self, every: u32) -> u32 {
        let every = every.clamp(1, DAY);
        (every - self.time.seconds() % every) * 1000 - u32::from(self.millisecond.min(999))
    }
}

#[cfg(test)]
mod tests;
