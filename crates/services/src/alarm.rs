// SPDX-License-Identifier: GPL-3.0-only

//! The alarms of the person. When they ring is in seconds since 2000 began, as [`calendar`](crate::calendar) counts,
//! because an alarm follows the date, also when the person changes it. What happens once one rings is in milliseconds
//! since the start, which nobody changes.

use crate::calendar::{DAY, weekday};

/// How many a person can have.
pub const COUNT: usize = 8;

/// Days of the week, with Monday in the lowest bit. An alarm without any rings once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Days(pub u8);

impl Days {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(0b111_1111);

    const fn has(self, day: u8) -> bool {
        self.0 >> day & 1 == 1
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Alarm {
    pub hour: u8,
    pub minute: u8,
    pub days: Days,
    pub is_on: bool,
}

impl Alarm {
    /// When it rings next, after this moment.
    fn next(&self, after: u32) -> Option<u32> {
        let first = after - after % DAY + u32::from(self.hour) * 3600 + u32::from(self.minute) * 60;
        let mut moments = (0..=7).map(|day| first + day * DAY).filter(|moment| *moment > after);
        moments.find(|moment| self.days == Days::NONE || self.days.has(weekday(*moment))).filter(|_| self.is_on)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Alarms {
    list: [Option<Alarm>; COUNT],
    /// All up to this moment had their turn.
    seen: u32,
}

impl Alarms {
    /// What was due before `now` does not ring any more.
    pub const fn new(list: [Option<Alarm>; COUNT], now: u32) -> Self {
        Self { list, seen: now }
    }

    pub const fn list(&self) -> &[Option<Alarm>; COUNT] {
        &self.list
    }

    /// The person changed the date. What lies between the old one and the new one does not ring.
    pub const fn moved(&mut self, now: u32) {
        self.seen = now;
    }

    /// When the next one rings, and which it is.
    pub fn next(&self) -> Option<(u32, Alarm)> {
        let moments = self.list.iter().flatten().filter_map(|alarm| Some((alarm.next(self.seen)?, *alarm)));
        moments.min_by_key(|(moment, _)| *moment)
    }

    /// The one that rings now, by its place in the list. When several are due, one rings for all. One without days turns
    /// itself off.
    pub fn due(&mut self, now: u32) -> Option<usize> {
        let is_due = |alarm: &Alarm| alarm.next(self.seen).is_some_and(|moment| moment <= now);
        let due = self.list.iter().position(|alarm| alarm.as_ref().is_some_and(is_due));
        for alarm in self.list.iter_mut().flatten().filter(|alarm| is_due(alarm)) {
            alarm.is_on &= alarm.days != Days::NONE;
        }
        self.seen = now;
        due
    }
}

/// How often the melody comes again, in milliseconds.
pub const AGAIN: u64 = 2_000;
const SNOOZE: u64 = 9 * 60_000;
/// It gives up when nobody is there.
const PATIENCE: u64 = 10 * 60_000;

/// What rings, from the first sound until a person or nobody ends it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Bell {
    #[default]
    Quiet,
    Ringing {
        since: u64,
    },
    Snoozed {
        until: u64,
    },
}

impl Bell {
    pub const fn ring(now: u64) -> Self {
        Self::Ringing { since: now }
    }

    pub const fn is_ringing(self) -> bool {
        matches!(self, Self::Ringing { .. })
    }

    /// A key was pressed. Back lets the person sleep a little more, and any other ends it.
    pub const fn key(self, is_back: bool, now: u64) -> Self {
        match self {
            Self::Ringing { .. } if is_back => Self::Snoozed { until: now + SNOOZE },
            Self::Ringing { .. } => Self::Quiet,
            other => other,
        }
    }

    /// Time went on.
    pub const fn look(self, now: u64) -> Self {
        match self {
            Self::Ringing { since } if now - since >= PATIENCE => Self::Quiet,
            Self::Snoozed { until } if now >= until => Self::ring(now),
            other => other,
        }
    }

    /// When to look again, at the latest.
    pub const fn wait(self, now: u64) -> Option<u64> {
        match self {
            Self::Quiet => None,
            Self::Ringing { .. } => Some(now + AGAIN),
            Self::Snoozed { until } => Some(until),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::{Stamp, seconds};

    fn moment(day: u8, hour: u8, minute: u8) -> u32 {
        seconds(Stamp { year: 2026, month: 12, day, hour, minute, second: 0 }).expect("a moment")
    }

    fn list(alarms: &[Alarm]) -> [Option<Alarm>; COUNT] {
        core::array::from_fn(|at| alarms.get(at).copied())
    }

    /// 25 December 2026 is a Friday.
    #[test]
    fn rings_on_its_days_and_once_without_any() {
        let work = Alarm { hour: 7, minute: 0, days: Days(0b1_1111), is_on: true };
        let once = Alarm { hour: 6, minute: 30, days: Days::NONE, is_on: true };
        let mut alarms = Alarms::new(list(&[work, once]), moment(25, 7, 0));
        assert_eq!(alarms.next(), Some((moment(26, 6, 30), once)));
        assert_eq!(alarms.due(moment(26, 6, 30) - 1), None);
        assert_eq!(alarms.due(moment(26, 6, 30)), Some(1));
        assert_eq!(alarms.due(moment(26, 6, 30)), None);
        // Neither the once again, nor the other on a weekend.
        assert_eq!(alarms.next(), Some((moment(28, 7, 0), work)));
    }

    #[test]
    fn a_change_of_the_date_rings_nothing_that_it_jumped_over() {
        let mut alarms =
            Alarms::new(list(&[Alarm { hour: 7, minute: 0, days: Days::ALL, is_on: true }]), moment(1, 8, 0));
        alarms.moved(moment(5, 9, 0));
        assert_eq!(alarms.due(moment(5, 9, 0)), None);
        // Back to before it, it rings again.
        alarms.moved(moment(5, 6, 59));
        assert_eq!(alarms.due(moment(5, 7, 0)), Some(0));
    }

    #[test]
    fn snoozes_rings_again_and_gives_up() {
        let bell = Bell::ring(0).key(true, 5_000);
        assert_eq!(bell.wait(5_000), Some(545_000));
        assert_eq!(bell.look(544_999), bell);
        let again = bell.look(545_000);
        assert!(again.is_ringing() && again.look(1_144_999).is_ringing());
        assert_eq!(again.look(1_145_000), Bell::Quiet);
        assert_eq!(again.key(false, 600_000), Bell::Quiet);
    }
}
