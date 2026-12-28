// SPDX-License-Identifier: GPL-3.0-only

//! How long this device was on the air in the last hour, whatever job it was for.
//!
//! A country gives a band a share of the time, and it means everything that a device sends. So one [`Airtime`] outlives
//! the jobs, and both radios write into the same one. Upstream measures the last signal, writes it in its log, and goes on.
//!
//! What is not exact is on the side of too much. The whole time from the order to send to the order to stop counts, also
//! the silences inside a signal. The hour goes in steps of five minutes, so what was sent is forgotten after 60 to 65.
//! And each of the three ranges of the chip counts as one, however many bands it has. A restart begins the hour again,
//! because the device keeps no record of what a person sent.

use core::cell::Cell;

use crate::{Frequency, Path, Refusal, Rules};

const MINUTE: u64 = 60_000;
const PART: u64 = 5 * MINUTE;
/// One more than an hour has, because the one that is running is not whole.
const PARTS: usize = 13;
/// One percent of an hour.
const PERCENT: u32 = 36_000;

pub struct Airtime {
    now: fn() -> u64,
    low: Hour,
    middle: Hour,
    high: Hour,
}

impl Airtime {
    /// `now` is in milliseconds from any start, and never goes back.
    pub const fn new(now: fn() -> u64) -> Self {
        Self { now, low: Hour::new(), middle: Hour::new(), high: Hour::new() }
    }

    /// Whether a signal could start now. To send asks again, so a yes that got old does no harm.
    pub fn allows(&self, rules: &Rules<'_>, frequency: Frequency) -> Result<(), Refusal> {
        self.hour(frequency).has_room(rules.limit(frequency)?, (self.now)())
    }

    /// The time runs from here until what this gives is dropped. [`Tuned::send`](crate::Tuned::send) does it for a chip.
    pub fn begin(&self, rules: &Rules<'_>, frequency: Frequency) -> Result<OnAir<'_>, Refusal> {
        let (limit, since) = (rules.limit(frequency)?, (self.now)());
        let hour = self.hour(frequency);
        hour.has_room(limit, since)?;
        Ok(OnAir { now: self.now, hour, limit, since })
    }

    const fn hour(&self, frequency: Frequency) -> &Hour {
        match frequency.path() {
            Path::Isolated | Path::Low => &self.low,
            Path::Middle => &self.middle,
            Path::High => &self.high,
        }
    }
}

impl Rules<'_> {
    /// How much of an hour may be on the air, in milliseconds. `None` is all of it.
    fn limit(&self, frequency: Frequency) -> Result<Option<u32>, Refusal> {
        Ok(match self.band(frequency.hertz())? {
            // A file that says nothing of the time leaves a 0.
            Some(band) if (1..100).contains(&band.duty) => Some(u32::from(band.duty) * PERCENT),
            _ => None,
        })
    }
}

/// A signal that is on the air.
pub struct OnAir<'a> {
    now: fn() -> u64,
    hour: &'a Hour,
    limit: Option<u32>,
    /// What came before is already written down.
    since: u64,
}

impl OnAir<'_> {
    /// Whether there still is time. Whoever sends for long asks now and then.
    pub fn confirm(&mut self) -> Result<(), Refusal> {
        let now = (self.now)();
        self.hour.add(self.since, now);
        self.since = now;
        self.hour.has_room(self.limit, now)
    }
}

impl Drop for OnAir<'_> {
    fn drop(&mut self) {
        // A signal that is shorter than the clock can tell still counts.
        self.hour.add(self.since, (self.now)() + 1);
    }
}

/// Milliseconds on the air in each part of the last hour. The place of a part is its number, over and over.
struct Hour {
    parts: [Cell<u32>; PARTS],
    /// The number of the newest part, from the start of the clock.
    newest: Cell<u64>,
}

impl Hour {
    const fn new() -> Self {
        Self { parts: [const { Cell::new(0) }; PARTS], newest: Cell::new(0) }
    }

    const fn part(&self, number: u64) -> &Cell<u32> {
        &self.parts[(number % PARTS as u64) as usize]
    }

    /// The numbers of the parts that are kept, from the oldest.
    fn kept(&self) -> impl Iterator<Item = u64> + use<> {
        let newest = self.newest.get();
        (newest + 1).saturating_sub(PARTS as u64)..=newest
    }

    /// Forgets what is over.
    fn turn(&self, now: u64) {
        let last = self.newest.replace(self.newest.get().max(now / PART));
        for new in self.kept().filter(|number| *number > last) {
            self.part(new).set(0);
        }
    }

    fn add(&self, since: u64, until: u64) {
        self.turn(until);
        for number in self.kept() {
            let (from, to) = (since.max(number * PART), until.min((number + 1) * PART));
            let part = self.part(number);
            part.set(part.get().saturating_add(to.saturating_sub(from) as u32));
        }
    }

    fn has_room(&self, limit: Option<u32>, now: u64) -> Result<(), Refusal> {
        let Some(limit) = limit else { return Ok(()) };
        self.turn(now);
        let mut used = self.parts.iter().map(Cell::get).fold(0, u32::saturating_add);
        if used < limit {
            return Ok(());
        }
        let mut free = now;
        for number in self.kept() {
            if used < limit {
                break;
            }
            used = used.saturating_sub(self.part(number).get());
            free = (number + PARTS as u64) * PART;
        }
        Err(Refusal::TimeUp { minutes: free.saturating_sub(now).div_ceil(MINUTE) as u8 })
    }
}
