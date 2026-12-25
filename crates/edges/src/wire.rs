// SPDX-License-Identifier: GPL-3.0-only

//! The microseconds of a 1-Wire bus, which one side pulls low and both let go.

use crate::PER_MICRO;

/// What whoever asks does to the wire: pull it low for some time, and then leave it alone. One bit is one of these, and
/// so is a reset. All of it is in microseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    /// Not at all when it is zero: this is only a look.
    pub low: u32,
    /// When to look at the wire, counted from when it was let go.
    pub look: Option<u32>,
    /// For how long nothing happens after that. More does no harm.
    pub rest: u32,
}

/// One thing that a slot does to the wire.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Pull,
    LetGo,
    Look,
}

impl Slot {
    /// The longest that no interrupt may come. It is the limit for all of the firmware.
    pub const ALONE: u32 = 20;

    /// What to do, and when, counted from the first of them.
    pub fn steps(self) -> impl Iterator<Item = (u32, Step)> {
        let pull = (self.low > 0).then_some([(0, Step::Pull), (self.low, Step::LetGo)]);
        let look = self.look.map(|look| (self.low + look, Step::Look));
        pull.into_iter().flatten().chain(look)
    }

    /// From when on no interrupt may come until the last step is done, if there is any such time.
    ///
    /// The low of a one has to be exact, and so has the look. A longer low has room for an interrupt or two, and so has
    /// the time before a look that comes late, as the one after a reset.
    pub const fn alone(&self) -> Option<u32> {
        let end = match self.look {
            Some(look) => self.low + look,
            None if self.low <= Self::ALONE => self.low,
            None => return None,
        };
        Some(end.saturating_sub(Self::ALONE))
    }
}

/// A key as the wire sees it.
pub trait Key {
    /// For how long to pull the wire too when it falls the next time. None is not at all.
    fn answer(&self) -> Option<u32>;

    /// The wire is high again after it was low for this long, whoever pulled it. What it gives is to be done now.
    fn rose(&mut self, low: u32) -> Option<Hold>;
}

/// Something that the key does by itself: wait, pull the wire, and let go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hold {
    pub after: u32,
    pub low: u32,
}

/// What to do to the wire at once, and when to [ring](Responder::ring).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    None,
    /// Ring after this long.
    Wait(u32),
    /// Pull the wire, and ring after this long.
    Pull(u32),
    LetGo,
}

impl<K: Key + ?Sized> Key for &mut K {
    fn answer(&self) -> Option<u32> {
        (**self).answer()
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        (**self).rose(low)
    }
}

/// Is a key on a wire, in the interrupts of an edge and of an alarm.
#[derive(Debug)]
pub struct Responder<K> {
    key: K,
    /// Asked ahead of time, because the reader looks right after the wire falls.
    answer: Option<u32>,
    /// When the wire fell, while it is low.
    fell: Option<u32>,
    /// It has to be pulled for this long when the alarm rings.
    pull: Option<u32>,
    /// The key itself holds the wire low now.
    is_pulling: bool,
}

impl<K: Key> Responder<K> {
    pub fn new(key: K) -> Self {
        let answer = key.answer();
        Self { key, answer, fell: None, pull: None, is_pulling: false }
    }

    pub const fn key(&mut self) -> &mut K {
        &mut self.key
    }

    /// The wire rose or fell, and this is where it is now. The time is in beats of the clock, and goes around.
    ///
    /// Two edges can be so close that there is one interrupt for both. Then the wire is where it was before, and there
    /// was a short pulse that is over.
    pub fn moved(&mut self, is_high: bool, now: u32) -> Action {
        // When the reader let go before the key answered, the key makes the wire fall again, and that is no news.
        if self.is_pulling && !is_high && self.fell.is_some() {
            return Action::None;
        }
        match (self.fell.take(), is_high) {
            (Some(fell), true) => self.rose(now.wrapping_sub(fell) / PER_MICRO),
            (None, false) => self.fall(now),
            (None, true) => match self.answer {
                // The reader let go already, and has yet to look.
                Some(_) => self.fall(now),
                None => self.rose(1),
            },
            (Some(fell), false) => match self.rose(now.wrapping_sub(fell) / PER_MICRO) {
                Action::None => self.fall(now),
                // A reader that pulls the wire before the key said that it is there does not wait for it.
                _ => {
                    self.pull = None;
                    self.fall(now)
                }
            },
        }
    }

    /// The time is over.
    pub fn ring(&mut self) -> Action {
        let pull = self.pull.take();
        self.is_pulling = pull.is_some();
        pull.map_or(Action::LetGo, Action::Pull)
    }

    fn fall(&mut self, now: u32) -> Action {
        self.fell = Some(now);
        let answer = self.answer.take();
        self.is_pulling = answer.is_some();
        answer.map_or(Action::None, Action::Pull)
    }

    fn rose(&mut self, low: u32) -> Action {
        let hold = self.key.rose(low);
        self.answer = self.key.answer();
        match hold {
            Some(Hold { after, low }) => {
                self.pull = Some(low);
                Action::Wait(after)
            }
            None => Action::None,
        }
    }
}
