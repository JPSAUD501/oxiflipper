// SPDX-License-Identifier: GPL-3.0-only

use crate::{Reading, Tire};

/// What a list of [`Latest`] can hold.
pub trait FromSensor: Copy + PartialEq {
    fn is_from_same_sensor(&self, other: &Self) -> bool;

    /// This message, with what an earlier one of the same sensor said and this one does not.
    fn after(self, earlier: Self) -> Self;
}

/// Who was heard, in the order in which they appeared, with the last thing each of them said. `W` is what else is worth
/// to know of a message, such as the frequency. Upstream stops at 50 sensors.
#[derive(Clone, Debug)]
pub struct Latest<T, W, const MOST: usize> {
    /// The first `count` of them are there.
    items: [Option<Seen<T, W>>; MOST],
    count: usize,
    /// The last message as it came, and when.
    last: Option<(T, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen<T, W> {
    pub heard: T,
    pub with: W,
    /// When it said the last thing, on the clock of [`Latest::add`].
    pub time: u32,
}

/// What became of a message, with its place in the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Added {
    New(usize),
    Again(usize),
    /// One of the repetitions that a sensor sends at once.
    Repeated,
    /// It is from a sensor that has no place any more.
    Full,
}

/// How long ago a sensor was heard, as far as that matters to a person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Age {
    Seconds(u8),
    Minutes(u8),
    /// So long ago that the weather may be another one.
    Old,
}

impl<T: FromSensor, W: Copy, const MOST: usize> Latest<T, W, MOST> {
    /// In milliseconds.
    const REPEATED: u32 = 500;

    pub const fn new() -> Self {
        Self { items: [None; MOST], count: 0, last: None }
    }

    /// `now` is in milliseconds, from any start, and may start again at zero.
    pub fn add(&mut self, heard: T, with: W, now: u32) -> Added {
        let last = self.last.replace((heard, now));
        if last.is_some_and(|(last, time)| last == heard && now.wrapping_sub(time) < Self::REPEATED) {
            return Added::Repeated;
        }
        let known = self.items().position(|item| item.heard.is_from_same_sensor(&heard));
        let at = known.unwrap_or(self.count);
        let Some(place) = self.items.get_mut(at) else { return Added::Full };
        let heard = place.map_or(heard, |earlier| heard.after(earlier.heard));
        *place = Some(Seen { heard, with, time: now });
        if known.is_some() {
            return Added::Again(at);
        }
        self.count += 1;
        Added::New(at)
    }

    pub fn items(&self) -> impl DoubleEndedIterator<Item = &Seen<T, W>> {
        self.items[..self.count].iter().flatten()
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn get(&self, at: usize) -> Option<&Seen<T, W>> {
        self.items.get(at)?.as_ref()
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

impl<T: FromSensor, W: Copy, const MOST: usize> Default for Latest<T, W, MOST> {
    fn default() -> Self {
        Self::new()
    }
}

impl Age {
    pub const fn of(seconds: u32) -> Self {
        match seconds {
            0..=60 => Self::Seconds(seconds as u8),
            61..3540 => Self::Minutes((seconds / 60) as u8),
            _ => Self::Old,
        }
    }
}

impl FromSensor for Reading {
    /// Two kinds of sensors can pick the same id, and so can two of one kind that are set to other channels.
    fn is_from_same_sensor(&self, other: &Self) -> bool {
        (self.sensor, self.id, self.channel) == (other.sensor, other.id, other.channel)
    }

    /// A LaCrosse never says the temperature and the humidity at once.
    fn after(self, earlier: Self) -> Self {
        Self {
            temperature: self.temperature.or(earlier.temperature),
            humidity: self.humidity.or(earlier.humidity),
            ..self
        }
    }
}

impl FromSensor for Tire {
    fn is_from_same_sensor(&self, other: &Self) -> bool {
        (self.sensor, self.id()) == (other.sensor, other.id())
    }

    fn after(self, _: Self) -> Self {
        self
    }
}
