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

/// In milliseconds, as all here.
const MINUTE: u32 = 60_000;
const PART: u32 = 5 * MINUTE;
/// One more than an hour has, because the one that is running is not whole.
const PARTS: u32 = 13;
/// One percent of an hour.
const PERCENT: u32 = 36_000;

pub struct Airtime {
    now: fn() -> u64,
    /// One for each of the three ranges.
    hours: [Hour; 3],
}

impl Airtime {
    /// `now` is in milliseconds from any start, and never goes back.
    pub const fn new(now: fn() -> u64) -> Self {
        Self { now, hours: [const { Hour::new() }; 3] }
    }

    /// Whether a signal could start now. To send asks again, so a yes that got old does no harm.
    pub fn allows(&self, rules: &Rules<'_>, frequency: Frequency) -> Result<(), Refusal> {
        self.hour(frequency).has_room(rules.limit(frequency)?, Moment::of((self.now)()))
    }

    /// The time runs from here until what this gives is dropped. [`Radio::send`](crate::Radio::send) does it for a chip.
    pub fn begin(&self, rules: &Rules<'_>, frequency: Frequency) -> Result<OnAir<'_>, Refusal> {
        let (limit, since) = (rules.limit(frequency)?, Moment::of((self.now)()));
        let hour = self.hour(frequency);
        hour.has_room(limit, since)?;
        Ok(OnAir { now: self.now, hour, limit, since })
    }

    const fn hour(&self, frequency: Frequency) -> &Hour {
        &self.hours[match frequency.path() {
            Path::Isolated | Path::Low => 0,
            Path::Middle => 1,
            Path::High => 2,
        }]
    }
}

/// A time by the part that it is in. The number of that fits for 40,000 years.
#[derive(Clone, Copy)]
struct Moment {
    part: u32,
    /// Since that began.
    into: u32,
}

impl Moment {
    fn of(time: u64) -> Self {
        let part = (time / u64::from(PART)) as u32;
        // What is left is less than a part, so the lower halves say all of it.
        Self { part, into: (time as u32).wrapping_sub(part.wrapping_mul(PART)) }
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
    since: Moment,
}

impl OnAir<'_> {
    /// Whether there still is time. Whoever sends for long asks now and then.
    pub fn confirm(&mut self) -> Result<(), Refusal> {
        let now = Moment::of((self.now)());
        self.hour.add(self.since, now);
        self.since = now;
        self.hour.has_room(self.limit, now)
    }
}

impl Drop for OnAir<'_> {
    fn drop(&mut self) {
        // A signal that is shorter than the clock can tell still counts.
        self.hour.add(self.since, Moment::of((self.now)() + 1));
    }
}

/// Milliseconds on the air in each part of the last hour. The place of a part is its number, over and over.
struct Hour {
    parts: [Cell<u32>; PARTS as usize],
    /// The number of the newest part, from the start of the clock.
    newest: Cell<u32>,
}

impl Hour {
    const fn new() -> Self {
        Self { parts: [const { Cell::new(0) }; PARTS as usize], newest: Cell::new(0) }
    }

    const fn part(&self, number: u32) -> &Cell<u32> {
        &self.parts[(number % PARTS) as usize]
    }

    /// Forgets what is over, and gives the number of the oldest part that is kept.
    fn turn(&self, now: u32) -> u32 {
        let (last, oldest) = (self.newest.replace(now), (now + 1).saturating_sub(PARTS));
        for new in oldest.max(last + 1)..=now {
            self.part(new).set(0);
        }
        oldest
    }

    fn add(&self, since: Moment, until: Moment) {
        let oldest = self.turn(until.part);
        for number in oldest.max(since.part)..=until.part {
            let to = if number == until.part { until.into } else { PART };
            let from = if number == since.part { since.into } else { 0 };
            let part = self.part(number);
            part.set(part.get() + (to - from));
        }
    }

    fn has_room(&self, limit: Option<u32>, now: Moment) -> Result<(), Refusal> {
        let Some(limit) = limit else { return Ok(()) };
        let mut number = self.turn(now.part);
        let mut used: u32 = self.parts.iter().map(Cell::get).sum();
        if used < limit {
            return Ok(());
        }
        // From the oldest on, each part that is forgotten gives its time back. All of them together are more than any limit.
        loop {
            used -= self.part(number).get();
            number += 1;
            if used < limit || number > now.part {
                break;
            }
        }
        let free = (number + PARTS - 1 - now.part) * PART - now.into;
        Err(Refusal::TimeUp { minutes: free.div_ceil(MINUTE) as u8 })
    }
}
