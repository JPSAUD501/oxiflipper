// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_stays::Stays;

use crate::{
    options::{Counts, Described, Kind, Options, Setting, Unset, Value, give, read},
    words::Both,
    work::By,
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
    const PAGE: &'static str = "settings.alarms";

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

/// How one is kept: a number that each alarm has exactly one of, and 0 for none. So nothing that is read can be an alarm
/// that there cannot be. A program has operations of its own for them.
struct Kept(Option<Alarm>);

const IN_A_DAY: i32 = 24 * 60;
const DAYS: i32 = 1 << 7;
const ALARMS: i32 = 2 * DAYS * IN_A_DAY;

impl Value for Kept {
    const KIND: Kind = Kind::Number { least: 0, most: ALARMS, step: 1 };

    fn say(&self, give: &mut dyn FnMut(&str)) {
        let number = self.0.map_or(0, |alarm| {
            1 + i32::from(alarm.is_on) + 2 * (i32::from(alarm.days.0) + DAYS * i32::from(alarm.minute))
        });
        give(Text::<12>::from_format(format_args!("{number}")).as_str());
    }

    fn read(text: &str) -> Option<Self> {
        let number = text.parse().ok().filter(|number| (0..=ALARMS).contains(number))?;
        let Some(number) = number.checked_sub(1).filter(|number| *number >= 0) else { return Some(Self(None)) };
        let minute = u16::try_from(number / 2 / DAYS).ok()?;
        let days = Days(u8::try_from(number / 2 % DAYS).ok()?);
        Some(Self(Some(Alarm { minute, days, is_on: number % 2 == 1, again: None })))
    }
}

impl Described for Alarms {
    const ALL: &'static [Setting<'static>] = &{
        let first = Setting {
            key: Self::KEYS[0],
            words: Both("Alarm", "Alarme"),
            kind: Kept::KIND,
            is_only_for_person: false,
            page: Self::PAGE,
            counts: Counts::AtOnce,
            now: "",
            first: "",
        };
        let mut all = [first; Self::MOST];
        let mut at = 1;
        while at < Self::MOST {
            all[at].key = Self::KEYS[at];
            at += 1;
        }
        all
    };
}

impl Options for Alarms {
    fn each(&self, to: &mut dyn FnMut(&Setting<'_>)) {
        for (setting, alarm) in Self::ALL.iter().zip(self.0) {
            give(setting, &Kept(alarm), &Kept(None), to);
        }
    }

    fn set(&mut self, key: &str, to: Option<&str>, _: By) -> Result<(), Unset> {
        let at = Self::KEYS.iter().position(|other| *other == key).ok_or(Unset::NotFound)?;
        self.0[at] = read(to, Kept(None))?.0;
        Ok(())
    }
}
