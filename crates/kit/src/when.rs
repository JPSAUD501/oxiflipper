// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Dial, Key, Line};

use crate::{Answer, Clock, DateTime, Hours, Order, is_day};

const HALVES: [&str; 2] = ["AM", "PM"];

/// A day, or a time of the day, that is set digit by digit as the person writes it. It is what whoever runs an app shows for
/// [`Ask::Date`](crate::Ask::Date) and [`Ask::Time`](crate::Ask::Time), and nothing for an app itself.
pub struct When {
    dial: Dial,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Date(Order),
    Time(Hours),
}

impl When {
    /// One that no calendar has can be corrected here, and only what has more digits is cut.
    pub fn date([year, month, day]: [u16; 3], order: Order) -> Self {
        let (year, month, day) = (year.min(9999), month.min(99), day.min(99));
        let text = match order {
            Order::DayMonthYear => Line::from_format(format_args!("{day:02}/{month:02}/{year:04}")),
            Order::MonthDayYear => Line::from_format(format_args!("{month:02}/{day:02}/{year:04}")),
            Order::YearMonthDay => Line::from_format(format_args!("{year:04}/{month:02}/{day:02}")),
        };
        Self { dial: Dial::new(text.as_str()), kind: Kind::Date(order) }
    }

    pub fn time([hour, minute]: [u8; 2], clock: &Clock) -> Self {
        let seconds = 3600 * u32::from(hour.min(23)) + 60 * u32::from(minute.min(59));
        let time = DateTime::from_seconds(seconds);
        let ((hour, half), [_, minute, _]) = (clock.hour(time), time.time());
        let dial = Dial::new(Line::from_format(format_args!("{hour:02}:{minute:02}")).as_str());
        let dial = match clock.hours {
            Hours::Day => dial,
            Hours::Half { .. } => dial.with_words(&HALVES, usize::from(half == HALVES[1])),
        };
        Self { dial, kind: Kind::Time(clock.hours) }
    }

    /// With this in its place, written as the dial has it: "25/12/2026", "14:32" or "02:32 PM".
    pub fn with_text(&self, text: &str) -> Self {
        let (digits, half) = text.split_once(' ').unwrap_or((text, ""));
        let dial = Dial::new(digits);
        let dial = match self.kind {
            Kind::Time(Hours::Half { .. }) => dial.with_words(&HALVES, usize::from(half == HALVES[1])),
            Kind::Date(_) | Kind::Time(Hours::Day) => dial,
        };
        Self { dial, kind: self.kind }
    }

    pub const fn dial(&self) -> &Dial {
        &self.dial
    }

    pub const fn is_date(&self) -> bool {
        matches!(self.kind, Kind::Date(_))
    }

    pub fn press(&mut self, key: Key) {
        self.dial.press(key);
    }

    /// None is that there is no such day, or no such time.
    pub fn answer(&self) -> Option<Answer<'static>> {
        let mut parts = self.dial.text().split(['/', ':']).map(|part| part.parse::<u16>().ok());
        let mut next = || parts.next().flatten();
        match self.kind {
            Kind::Date(order) => {
                let (first, second, third) = (next()?, next()?, next()?);
                let date = match order {
                    Order::DayMonthYear => [third, second, first],
                    Order::MonthDayYear => [third, first, second],
                    Order::YearMonthDay => [first, second, third],
                };
                is_day(date).then_some(Answer::Date(date))
            }
            Kind::Time(hours) => {
                let (hour, minute) = (next()?, next()?);
                let hour = match (hours, self.dial.selected()) {
                    (Hours::Day, _) => hour,
                    // The hour after midnight is written as 12 or as 0, and the one after noon only as 12.
                    (Hours::Half { .. }, 0) if hour <= 12 => hour % 12,
                    (Hours::Half { .. }, 1) if (1..=12).contains(&hour) => hour % 12 + 12,
                    (Hours::Half { .. }, _) => return None,
                };
                (hour < 24 && minute < 60).then_some(Answer::Time([hour as u8, minute as u8]))
            }
        }
    }
}
