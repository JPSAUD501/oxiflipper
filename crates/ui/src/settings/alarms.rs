// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::{
    options::{Counts, Described, Kind, Numbers, Options, Page, Row, Table, Words},
    words::Both,
};

/// One that the person made. It stays when it is off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Alarm {
    /// Minutes since midnight.
    minute: u16,
    pub days: Days,
    pub is_on: bool,
    /// The person put it off, and this is when it rings again. It is in no file: it is over in a few minutes.
    again: Option<u16>,
}

impl Alarm {
    /// What a new one begins with.
    pub const FIRST: Self = Self { minute: 7 * 60, days: Days::NONE, is_on: true, again: None };

    /// There is no other time in a day.
    pub const fn at(hour: u8, minute: u8) -> Option<Self> {
        if hour < 24 && minute < 60 {
            Some(Self { minute: hour as u16 * 60 + minute as u16, ..Self::FIRST })
        } else {
            None
        }
    }

    pub const fn hour(self) -> u8 {
        (self.minute / 60) as u8
    }

    pub const fn minute(self) -> u8 {
        (self.minute % 60) as u8
    }

    /// The same one, at the time of the other.
    #[must_use]
    pub const fn moved_to(self, other: Self) -> Self {
        Self { minute: other.minute, again: None, ..self }
    }

    /// On when it was off, and off when it was on, also when it is to ring again soon.
    #[must_use]
    pub const fn turned(self) -> Self {
        Self { is_on: !self.is_on, again: None, ..self }
    }

    /// The hour and the minute at which one that was put off rings again.
    pub const fn again(self) -> Option<(u8, u8)> {
        match self.again {
            Some(minute) => Some(((minute / 60) as u8, (minute % 60) as u8)),
            None => None,
        }
    }

    /// The same one, put off to this minute of the day, or not any more.
    #[must_use]
    pub const fn put_off(self, to: Option<u16>) -> Self {
        Self { again: to, ..self }
    }
}

/// The days that it rings on, from Monday. With none of them it rings once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Days(u8);

impl Days {
    pub const NONE: Self = Self(0);
    pub const EVERY: Self = Self(0b111_1111);
    pub const WEEK: Self = Self(0b001_1111);
    pub const WEEKEND: Self = Self(0b110_0000);

    /// From 0 for Monday to 6 for Sunday.
    pub const fn has(self, day: usize) -> bool {
        day < 7 && self.0 >> day & 1 == 1
    }

    #[must_use]
    pub const fn turned(self, day: usize) -> Self {
        if day < 7 { Self(self.0 ^ 1 << day) } else { self }
    }
}

/// All of them, in the order they were made.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Alarms([Option<Alarm>; Self::MOST]);

impl Alarms {
    pub const MOST: usize = 8;
    const KEYS: [&'static str; Self::MOST] =
        ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth"];

    pub fn iter(&self) -> impl Iterator<Item = Alarm> + '_ {
        self.0.iter().flatten().copied()
    }

    pub fn count(&self) -> usize {
        self.iter().count()
    }

    pub fn get(&self, at: usize) -> Option<Alarm> {
        self.iter().nth(at)
    }

    /// Changes this one, or makes a new one at the end. Says which it is, or nothing when there is no room.
    pub fn put(&mut self, at: Option<usize>, alarm: Alarm) -> Option<usize> {
        self.close_up();
        let at = at.unwrap_or(self.count());
        *self.0.get_mut(at)? = Some(alarm);
        Some(at)
    }

    pub fn remove(&mut self, at: usize) -> Option<Alarm> {
        self.close_up();
        let alarm = self.0.get_mut(at)?.take();
        self.close_up();
        alarm
    }

    /// Whoever brings the settings back gives them one by one, in any order.
    fn close_up(&mut self) {
        let mut kept = [None; Self::MOST];
        kept.iter_mut().zip(self.iter()).for_each(|(place, alarm)| *place = Some(alarm));
        self.0 = kept;
    }
}

const IN_A_DAY: i32 = 24 * 60;
const DAYS: i32 = 1 << 7;
const ALARMS: i32 = 2 * DAYS * IN_A_DAY;

/// How one is kept: a number that each alarm has exactly one of, and 0 for none. So nothing that is read can be an alarm
/// that there cannot be. A program has operations of its own for them.
fn number_of(alarm: Option<Alarm>) -> i32 {
    alarm.map_or(0, |Alarm { minute, days, is_on, .. }| {
        1 + i32::from(is_on) + 2 * (i32::from(days.0) + DAYS * i32::from(minute))
    })
}

/// There is none for a number that no alarm has.
fn alarm_of(number: i32) -> Option<Option<Alarm>> {
    let Some(number) = number.checked_sub(1).filter(|number| *number >= 0) else { return Some(None) };
    let minute = u16::try_from(number / 2 / DAYS).ok().filter(|minute| i32::from(*minute) < IN_A_DAY)?;
    let days = Days(u8::try_from(number / 2 % DAYS).ok()?);
    Some(Some(Alarm { minute, days, is_on: number % 2 == 1, again: None }))
}

impl Described for Alarms {
    const TABLE: &'static Table = &Table {
        page: Page::One("settings.alarms"),
        rows: &{
            let mut rows = [Row {
                key: "",
                kind: &Kind::Number { least: 0, most: ALARMS, step: 1 },
                asks: None,
                counts: Counts::AtOnce,
            }; Self::MOST];
            let mut at = 0;
            while at < Self::MOST {
                rows[at].key = Self::KEYS[at];
                at += 1;
            }
            rows
        },
    };

    const WORDS: &'static [Words] = &[Words::of(Both("Alarm", "Alarme")); Self::MOST];

    const NEW: &'static Self = &Self([None; Self::MOST]);
    type New = Self;
}

impl Options for Alarms {
    fn numbers(&self, into: &mut Numbers) {
        into.iter_mut().zip(self.0).for_each(|(number, alarm)| *number = number_of(alarm));
    }

    fn take(&mut self, from: &Numbers) {
        for (place, number) in self.0.iter_mut().zip(from) {
            // One that is put off and stays as it was still rings again.
            if let Some(alarm) = alarm_of(*number).filter(|_| *number != number_of(*place)) {
                *place = alarm;
            }
        }
    }
}
