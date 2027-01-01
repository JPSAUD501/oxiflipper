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

/// A slot as numbers of a timer that counts microseconds and starts when the wire is pulled. At each one something is
/// done without the core, so none of them is late, whatever the core is at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Course {
    pub let_go: u16,
    pub look: u16,
    /// The timer stops here.
    pub end: u16,
    /// What is left of the rest by then, in microseconds. No timer is needed for it, because more does no harm.
    pub left: u32,
}

impl Slot {
    /// The longest part of a slot that a timer counts. A key takes a wire that is low for much less as one that lost its
    /// reader, so no slot pulls it for longer.
    pub const LONGEST: u32 = 20_000;

    /// Every slot goes through all of it. One that does not pull lets go of a wire that is high already, and what is seen
    /// at a look that nobody asked for is forgotten.
    pub fn course(self) -> Course {
        // A timer does nothing at zero, and no two of them may be at once.
        let part = |time: u32| time.clamp(1, Self::LONGEST) as u16;
        let let_go = part(self.low);
        let look = let_go + part(self.look.unwrap_or_default());
        Course { let_go, look, end: look + part(self.rest), left: self.rest.saturating_sub(Self::LONGEST) }
    }
}

/// A key as the wire sees it.
pub trait Key {
    /// For how long to pull the wire too when it falls the next time. None is not at all.
    fn answer(&self) -> Option<u32>;

    /// The wire is high again after it was low for this long, whoever pulled it. What it gives is to be done now.
    fn rose(&mut self, low: u32) -> Option<Hold>;

    /// Somebody pulled the wire before the key did what its last [`Hold`] says, so how long it is low now does not only
    /// follow from that.
    fn missed(&mut self);

    /// Whether the reader may go on at overdrive speed. Then it looks 2 us after it pulls the wire, and an interrupt for
    /// each edge comes too late for that. A key that only waits for a reset says no.
    fn is_fast(&self) -> bool;
}

/// The wire itself, for whoever stays with it.
pub trait Contact {
    /// Where the wire is now, if it moved since this was asked the last time.
    fn moved(&mut self) -> Option<bool>;
    /// In beats of the clock. It goes around.
    fn now(&mut self) -> u32;
    fn pull(&mut self);
    fn let_go(&mut self);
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

    fn missed(&mut self) {
        (**self).missed();
    }

    fn is_fast(&self) -> bool {
        (**self).is_fast()
    }
}

/// Is a key on a wire, in the interrupts of an edge and of an alarm. At overdrive speed it [stays](Self::stay) in one.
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
    /// It stayed for too long, and hears nothing until the alarm rings.
    is_resting: bool,
}

impl<K: Key> Responder<K> {
    /// A reader that is away for longer than this, in microseconds, has to start over. It is upstream's limit.
    pub const PATIENCE: u32 = 15_000;
    /// How long a key may stay. All that is less urgent waits meanwhile, and our clock is wrong when it waits for 1 s. A
    /// DS1996 is read whole in 0.7 s.
    pub const LONGEST_STAY: u32 = 900_000;
    /// How long everybody else has their turn after that.
    pub const REST: u32 = 20_000;

    pub fn new(key: K) -> Self {
        let answer = key.answer();
        Self { key, answer, fell: None, pull: None, is_pulling: false, is_resting: false }
    }

    pub const fn key(&mut self) -> &mut K {
        &mut self.key
    }

    /// The wire rose or fell, and this is where it is now. The time is in beats of the clock, and goes around.
    ///
    /// Two edges can be so close that there is one interrupt for both. Then the wire is where it was before, and there
    /// was a short pulse that is over.
    pub fn moved(&mut self, is_high: bool, now: u32) -> Action {
        if self.is_resting {
            return Action::None;
        }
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
                    let action = self.fall(now);
                    self.pull = None;
                    action
                }
            },
        }
    }

    /// The time is over.
    pub fn ring(&mut self) -> Action {
        self.is_resting = false;
        let pull = self.pull.take();
        self.is_pulling = pull.is_some();
        pull.map_or(Action::LetGo, Action::Pull)
    }

    /// Whether the interrupt of an edge has to [stay](Self::stay).
    pub fn is_fast(&self) -> bool {
        !self.is_resting && self.key.is_fast()
    }

    /// Goes on with the wire itself for as long as the key is fast and the reader is there. It starts with what the last
    /// edge asked for, and gives what is left to do at the end.
    pub fn stay(&mut self, wire: &mut impl Contact, mut action: Action) -> Action {
        let is_over = |now: u32, since: u32, time: u32| now.wrapping_sub(since) >= time * PER_MICRO;
        let start = wire.now();
        let mut moved = start;
        let (mut alarm, mut is_fast) = (None, true);
        loop {
            match action {
                Action::None => {}
                Action::LetGo => wire.let_go(),
                Action::Wait(time) => alarm = Some((wire.now(), time)),
                Action::Pull(time) => {
                    wire.pull();
                    alarm = Some((wire.now(), time));
                }
            }
            action = loop {
                let now = wire.now();
                if let Some(is_high) = wire.moved() {
                    moved = now;
                    let action = self.moved(is_high, now);
                    is_fast = self.is_fast();
                    break action;
                }
                match alarm {
                    Some((since, time)) if is_over(now, since, time) => {
                        alarm = None;
                        break self.ring();
                    }
                    Some(_) => {}
                    None if !is_fast || is_over(now, moved, Self::PATIENCE) => return Action::None,
                    None if is_over(now, start, Self::LONGEST_STAY) => {
                        self.is_resting = true;
                        self.fell = None;
                        return Action::Wait(Self::REST);
                    }
                    None => {}
                }
            };
        }
    }

    fn fall(&mut self, now: u32) -> Action {
        self.fell = Some(now);
        if self.pull.is_some() {
            self.key.missed();
        }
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
