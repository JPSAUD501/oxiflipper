// SPDX-License-Identifier: GPL-3.0-only

//! How the battery is, when charging stops, and what happens when it is almost empty. Times are milliseconds since the
//! start.

use oxiflipper_parts::charger::{Phase, State};

/// Everything that both chips say, read together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    /// From 0 to 100.
    pub level: u8,
    /// How much of what fitted when it was new still does, from 0 to 100.
    pub health: u8,
    pub millivolts: u16,
    /// Below zero, the battery gives.
    pub milliamperes: i16,
    /// In tenths of a degree Celsius.
    pub temperature: i16,
    /// What is left and what fits, in milliampere-hours.
    pub left: u16,
    pub fits: u16,
    /// Until it is empty, or full while it charges. The gauge guesses it from what goes on right now.
    pub minutes: Option<u16>,
    /// The gauge asks to turn off.
    pub is_empty: bool,
    pub charger: State,
}

/// What the battery does, in the one word that a person wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// It feeds the device.
    Feeds,
    Charging,
    Full,
    /// The cable is there, and we keep it from charging.
    Held,
    /// The cable is there, and the charger does nothing with it. Its faults may say why.
    Rests,
}

/// Up to which level the cable fills the battery. A battery that is kept below full lasts for more years.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Limit(Option<u8>);

impl Limit {
    pub const NONE: Self = Self(None);

    /// From 5 % on, in the steps of upstream's settings. 100 is no limit.
    pub const fn new(percent: u8) -> Self {
        match percent {
            100.. => Self::NONE,
            ..=5 => Self(Some(5)),
            _ => Self(Some(percent)),
        }
    }
}

/// Decides whether the battery may charge.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cap {
    /// It got to the limit, and has not fallen far enough below it yet.
    has_enough: bool,
}

impl Cap {
    /// Upstream starts again 1 % below, and so goes on and off around the limit for as long as the cable is there.
    const BELOW: u8 = 5;

    pub fn may_charge(&mut self, level: u8, limit: Limit, is_paused: bool) -> bool {
        self.has_enough = limit.0.is_some_and(|limit| {
            let again = if self.has_enough { limit.saturating_sub(Self::BELOW) } else { limit };
            level >= again.max(1)
        });
        !self.has_enough && !is_paused
    }
}

impl Reading {
    /// `may_charge` is what [`Cap`] said last.
    pub fn in_use(&self, may_charge: bool) -> Use {
        if !self.charger.has_cable() {
            return Use::Feeds;
        }
        match self.charger.phase {
            _ if self.level >= 100 => Use::Full,
            Phase::Done => Use::Full,
            _ if !may_charge => Use::Held,
            Phase::Careful | Phase::Charging => Use::Charging,
            Phase::Idle => Use::Rests,
        }
    }
}

/// Tells once that little is left, and again only after it was charged.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Low {
    is_told: bool,
}

impl Low {
    const LEVEL: u8 = 10;

    pub fn look(&mut self, level: u8, has_cable: bool) -> bool {
        let is_low = level <= Self::LEVEL && !has_cable;
        let is_news = is_low && !self.is_told;
        // Around 10 % the gauge goes up and down by itself, so only a cable makes it news again.
        self.is_told = is_low || self.is_told && !has_cable;
        is_news
    }
}

/// The time that a person has to find a cable before the device turns off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Empty {
    #[default]
    Not,
    /// It turns off then.
    Counting {
        end: u64,
        /// The person has seen it and wants to go on until the last moment.
        is_hidden: bool,
    },
    /// The person said to stay on, and is asked again then.
    Stays { until: u64 },
}

/// What to do about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Notice {
    None,
    /// The device turns off in this many seconds.
    Show(u8),
    TurnOff,
}

/// What the person says to it. Turning off at once needs no word here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Finish what they do. The count goes on.
    Hide,
    /// Stay on, and be asked again later.
    Stay,
}

impl Empty {
    /// As upstream.
    const TIME: u64 = 90_000;
    /// The last part of it comes back also when the person hid it.
    const LAST: u64 = 15_000;
    const STAYS: u64 = 5 * 60_000;

    pub fn look(&mut self, now: u64, is_empty: bool, has_cable: bool) -> Notice {
        if !is_empty || has_cable {
            *self = Self::Not;
        } else if *self == Self::Not || matches!(self, Self::Stays { until } if now >= *until) {
            *self = Self::Counting { end: now + Self::TIME, is_hidden: false };
        }
        match *self {
            Self::Counting { end, .. } if now >= end => Notice::TurnOff,
            Self::Counting { end, is_hidden } if !is_hidden || end - now <= Self::LAST => {
                Notice::Show((end - now).div_ceil(1000) as u8)
            }
            _ => Notice::None,
        }
    }

    pub fn answer(&mut self, answer: Answer, now: u64) {
        if let Self::Counting { is_hidden, .. } = self {
            match answer {
                Answer::Hide => *is_hidden = true,
                Answer::Stay => *self = Self::Stays { until: now + Self::STAYS },
            }
        }
    }
}

/// Turns the device off when nobody used it for a while.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Alone {
    since: u64,
}

impl Alone {
    /// Whether it is time. `is_busy` is for work that goes on, a cable, and whatever else the time does not count with.
    pub fn look(&mut self, now: u64, used: u64, is_busy: bool, after: Option<u64>) -> bool {
        self.since = if is_busy { now } else { self.since.max(used) };
        after.is_some_and(|after| now - self.since >= after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charging_stops_at_the_limit_and_starts_again_well_below() {
        let mut cap = Cap::default();
        let limit = Limit::new(80);
        let levels = [(79, true), (80, false), (79, false), (76, false), (75, false), (74, true), (79, true)];
        for (level, may) in levels {
            assert_eq!(cap.may_charge(level, limit, false), may, "at {level} %");
        }
        assert!(cap.may_charge(100, Limit::new(100), false));
        assert!(!cap.may_charge(20, Limit::NONE, true));
        // The lowest one still starts again.
        let mut cap = Cap { has_enough: true };
        assert!(cap.may_charge(0, Limit::new(5), false));
    }

    #[test]
    fn low_is_told_once_until_a_cable_was_there() {
        let mut low = Low::default();
        let looks = [(11, false, false), (10, false, true), (9, false, false), (11, false, false), (10, false, false)];
        for (level, cable, news) in looks {
            assert_eq!(low.look(level, cable), news);
        }
        assert!(!low.look(9, true) && low.look(9, false));
    }

    #[test]
    fn empty_counts_down_hides_and_stays_on() {
        let mut empty = Empty::default();
        assert_eq!(empty.look(1_000, true, false), Notice::Show(90));
        empty.answer(Answer::Hide, 2_000);
        assert_eq!(empty.look(75_999, true, false), Notice::None);
        assert_eq!(empty.look(76_000, true, false), Notice::Show(15));
        empty.answer(Answer::Stay, 80_000);
        assert_eq!(empty.look(379_999, true, false), Notice::None);
        assert_eq!(empty.look(380_000, true, false), Notice::Show(90));
        assert_eq!(empty.look(470_000, true, false), Notice::TurnOff);

        // A cable ends it, and the next time counts from the start.
        assert_eq!(empty.look(470_001, true, true), Notice::None);
        assert_eq!(empty.look(480_000, true, false), Notice::Show(90));
    }

    #[test]
    fn turns_off_after_a_time_that_does_not_count_while_it_works() {
        let mut alone = Alone::default();
        let after = Some(300_000);
        assert!(!alone.look(299_999, 0, false, after));
        assert!(!alone.look(300_000, 0, true, after));
        assert!(!alone.look(599_999, 0, false, after));
        assert!(alone.look(600_000, 0, false, after));
        assert!(!alone.look(600_000, 500_000, false, after));
        assert!(!alone.look(u64::MAX, 0, false, None));
    }
}
