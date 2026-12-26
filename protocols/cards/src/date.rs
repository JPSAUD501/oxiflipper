// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

/// A day, as the card has it. The parts compare in the order in which they are here.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// The time of day where the card was used.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub struct Moment {
    pub date: Date,
    pub time: Time,
}

const DAY: i64 = 24 * 60 * 60;

impl Date {
    /// Only a day that there is.
    pub const fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if month == 0 || month > 12 || day == 0 || day > days_of(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// The first day of a year.
    pub(crate) const fn start_of(year: u16) -> Self {
        Self { year, month: 1, day: 1 }
    }

    /// Days since the first of 1970. The count goes in whole cycles of 400 years, which all have the same days.
    pub const fn number(self) -> i32 {
        // A year from March on has its odd day at the end.
        let year = self.year as i32 - (self.month < 3) as i32;
        let month = (self.month as i32 + 9) % 12;
        let of_year = (153 * month + 2) / 5 + self.day as i32 - 1;
        let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
        year * 365 + leaps + of_year - 719_468
    }

    pub const fn with_number(number: i32) -> Self {
        let days = number + 719_468;
        let cycle = days.div_euclid(146_097);
        let of_cycle = days.rem_euclid(146_097);
        let years = (of_cycle - of_cycle / 1460 + of_cycle / 36_524 - of_cycle / 146_096) / 365;
        let of_year = of_cycle - (365 * years + years / 4 - years / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        Self { year: (cycle * 400 + years + (month < 3) as i32) as u16, month: month as u8, day: day as u8 }
    }

    pub const fn plus(self, days: i32) -> Self {
        Self::with_number(self.number() + days)
    }

    /// 0 is Sunday.
    const fn weekday(self) -> i32 {
        (self.number() + 4).rem_euclid(7)
    }
}

const fn days_of(year: u16, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        _ => 31,
    }
}

impl Time {
    pub const fn new(hour: u8, minute: u8, second: u8) -> Option<Self> {
        if hour < 24 && minute < 60 && second < 60 { Some(Self { hour, minute, second }) } else { None }
    }

    /// None is past the end of the day.
    pub const fn of_minutes(minutes: u16) -> Option<Self> {
        if minutes < 24 * 60 {
            Some(Self { hour: (minutes / 60) as u8, minute: (minutes % 60) as u8, second: 0 })
        } else {
            None
        }
    }
}

impl Moment {
    /// Seconds since the beginning of 1970.
    pub const fn number(self) -> i64 {
        let Time { hour, minute, second } = self.time;
        self.date.number() as i64 * DAY + hour as i64 * 3600 + minute as i64 * 60 + second as i64
    }

    pub const fn with_number(number: i64) -> Self {
        let of_day = number.rem_euclid(DAY) as u32;
        let time = Time { hour: (of_day / 3600) as u8, minute: (of_day / 60 % 60) as u8, second: (of_day % 60) as u8 };
        Self { date: Date::with_number(number.div_euclid(DAY) as i32), time }
    }

    pub const fn plus(self, seconds: i64) -> Self {
        Self::with_number(self.number() + seconds)
    }

    /// What a clock in California says when it is this late in Greenwich.
    ///
    /// Summer goes from the second Sunday of March to the first of November, and changes at 2 in the morning. That is the
    /// law since 2007, before which the cards of today did not exist.
    pub(crate) const fn in_california(self) -> Self {
        const WINTER: i64 = -8 * 3600;
        let march = Date { year: self.date.year, month: 3, day: 8 };
        let november = Date { year: self.date.year, month: 11, day: 1 };
        let starts = first_sunday(march) as i64 * DAY + 10 * 3600;
        let ends = first_sunday(november) as i64 * DAY + 9 * 3600;
        let number = self.number();
        let summer = if number >= starts && number < ends { 3600 } else { 0 };
        self.plus(WINTER + summer)
    }
}

/// The first Sunday from this day on.
const fn first_sunday(from: Date) -> i32 {
    from.number() + (7 - from.weekday()) % 7
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dates are those of `date` from GNU, with the time zone America/Los_Angeles.
    #[test]
    fn a_day_and_a_clock_are_those_of_the_calendar() {
        for (number, date) in [
            (0, (1970, 1, 1)),
            (3652, (1980, 1, 1)),
            (9861, (1996, 12, 31)),
            (9862, (1997, 1, 1)),
            (11016, (2000, 2, 29)),
            (20089, (2025, 1, 1)),
            (47540, (2100, 2, 28)),
            (47541, (2100, 3, 1)),
        ] {
            let date = Date { year: date.0, month: date.1, day: date.2 };
            assert_eq!((Date::with_number(number), date.number()), (date, number));
        }
        for (greenwich, day, hour, minute) in [
            // 2025-03-09 09:59:59 and one second later.
            (1_741_514_399, 9, 1, 59),
            (1_741_514_400, 9, 3, 0),
            // 2025-11-02 08:59:59 and one second later.
            (1_762_073_999, 2, 1, 59),
            (1_762_074_000, 2, 1, 0),
        ] {
            let there = Moment::with_number(greenwich).in_california();
            assert_eq!((there.date.day, there.time.hour, there.time.minute), (day, hour, minute));
        }
    }
}
