// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Poll, Waker};

use crate::{Parts, Why};

/// Who has each part of the header.
///
/// Whoever wants some asks for them, and hears at once whether they can have them. They have them as soon as whoever had
/// them before let go, which that one is told to do. What a job takes out of its loan, such as one pin, it can keep for
/// longer than the loan, and the next one waits for that too. So no part ever has two owners.
///
/// A job brings [`Parts::BROUGHT`] itself, because it has the turn of what they belong to. Who asks for them by name is
/// only written down, so that others see who has them.
#[derive(Debug)]
pub struct Lending<N, const PLACES: usize> {
    /// Nobody gets anything before the board gave the parts away.
    is_open: bool,
    /// What is out of what somebody brought.
    brought: Parts,
    next: u32,
    loans: [Option<Entry<N>>; PLACES],
}

#[derive(Debug)]
struct Entry<N> {
    number: u32,
    by: N,
    parts: Parts,
    /// What the job took out of it, and out of what it brought, and still has.
    out: Parts,
    manner: Manner,
    /// The parts are its own, and nobody else has any of them.
    has: bool,
    /// Nobody has this loan any more, and only what is out is not back yet.
    is_over: bool,
    is_fed: bool,
    lost: Option<Lost>,
    waker: Option<Waker>,
}

/// What to do about somebody who has a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// Nothing. The answer is no.
    Asks,
    /// It has to let go, because the person wants this now.
    TakesOver,
    /// Waits until nobody else wants it, and lets go of it for whoever asks. It is for a port that waits for a module to
    /// call.
    Behind,
}

/// Why a loan is over before the one who has it wanted that. It gives back what it has then, at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// Somebody else has the parts now.
    TakenAway,
    /// The 5 V that it needs are off.
    NoPower(Why),
}

impl<N, const PLACES: usize> Lending<N, PLACES> {
    pub const fn new() -> Self {
        Self { is_open: false, brought: Parts::NOTHING, next: 0, loans: [const { None }; PLACES] }
    }

    pub const fn open(&mut self) {
        self.is_open = true;
    }

    /// The number of the loan, or who has a part of it. That is nobody when there are too many loans. One that is fed is
    /// over with the 5 V.
    pub fn ask(&mut self, by: N, parts: Parts, manner: Manner, is_fed: bool) -> Result<u32, Option<&N>> {
        let refuses = |entry: &Entry<N>| {
            manner == Manner::Asks && entry.is_wanted() && entry.manner != Manner::Behind && entry.keeps().meets(parts)
        };
        if let Some(place) = self.loans.iter().position(|place| place.as_ref().is_some_and(refuses)) {
            return Err(self.loans[place].as_ref().map(|entry| &entry.by));
        }
        let Some(place) = self.loans.iter().position(Option::is_none).filter(|_| self.is_open) else {
            return Err(None);
        };
        if manner != Manner::Behind {
            for entry in self.loans.iter_mut().flatten() {
                // One that is behind and has nothing yet goes on waiting.
                let has_to_go = entry.has || entry.manner != Manner::Behind;
                if has_to_go && entry.is_wanted() && entry.keeps().meets(parts) {
                    entry.lose(Lost::TakenAway);
                }
            }
            self.wake_waiting();
        }
        let number = self.next;
        self.next = self.next.wrapping_add(1);
        self.loans[place] = Some(Entry {
            number,
            by,
            parts,
            out: Parts::NOTHING,
            manner,
            has: false,
            is_over: false,
            is_fed,
            lost: None,
            waker: None,
        });
        Ok(number)
    }

    fn entry(&mut self, number: u32) -> Option<&mut Entry<N>> {
        self.loans.iter_mut().flatten().find(|entry| entry.number == number)
    }

    /// Ready once nobody else has the parts. Without a waker it is only a look.
    pub fn poll(&mut self, number: u32, waker: Option<&Waker>) -> Poll<Result<(), Lost>> {
        let Some(entry) = self.entry(number) else { return Poll::Pending };
        entry.wakes(waker);
        if let Some(lost) = entry.lost {
            return Poll::Ready(Err(lost));
        }
        if entry.has {
            return Poll::Ready(Ok(()));
        }
        let (parts, turn) = (entry.parts, entry.turn());
        let goes_first = |other: &Entry<N>| {
            other.number != number
                && other.keeps().meets(parts)
                && (other.has || other.is_over || (other.lost.is_none() && other.turn() < turn))
        };
        if self.loans.iter().flatten().any(goes_first) {
            return Poll::Pending;
        }
        if let Some(entry) = self.entry(number) {
            entry.has = true;
        }
        Poll::Ready(Ok(()))
    }

    /// Ready once the loan is lost. Without a waker it is only a look.
    pub fn poll_lost(&mut self, number: u32, waker: Option<&Waker>) -> Poll<Lost> {
        let Some(entry) = self.entry(number) else { return Poll::Pending };
        entry.wakes(waker);
        entry.lost.map_or(Poll::Pending, Poll::Ready)
    }

    /// Whether it lets go of the parts for whoever asks. One that is behind can stop that for as long as it has something
    /// to do.
    pub fn stay_behind(&mut self, number: u32, is_behind: bool) {
        if let Some(entry) = self.entry(number) {
            entry.manner = if is_behind { Manner::Behind } else { Manner::Asks };
        }
    }

    /// The loan is over. What is out comes back by itself.
    pub fn give_back(&mut self, number: u32) {
        if let Some(entry) = self.entry(number) {
            entry.is_over = true;
            entry.waker = None;
        }
        self.clear();
    }

    /// Somebody has just these parts of the ones that a job brings, so nobody else can have any of them.
    pub fn bring(&mut self, parts: Parts) {
        self.brought = self.brought.without(parts);
    }

    /// Takes these parts out of a loan, or out of what the job `brings`, for one use. Says whether they were there.
    pub fn take_out(&mut self, number: u32, parts: Parts, brings: Parts) -> bool {
        let there = brings.without(self.brought);
        let Some(entry) = self.entry(number).filter(|entry| entry.has && entry.is_wanted()) else { return false };
        if !entry.parts.without(entry.out).without(Parts::BROUGHT).and(there).has(parts) {
            return false;
        }
        entry.out = entry.out.and(parts);
        self.brought = self.brought.and(parts.both(Parts::BROUGHT));
        true
    }

    /// Whether one of these is out of what somebody brought.
    pub const fn is_out(&self, parts: Parts) -> bool {
        self.brought.meets(parts)
    }

    pub fn put_back(&mut self, number: u32, parts: Parts) {
        self.brought = self.brought.without(parts);
        if let Some(entry) = self.entry(number) {
            entry.out = entry.out.without(parts);
        }
        self.clear();
    }

    fn clear(&mut self) {
        for place in &mut self.loans {
            place.take_if(|entry| entry.is_over && entry.out.is_empty());
        }
        self.wake_waiting();
    }

    /// Somebody who was before them may be gone.
    fn wake_waiting(&self) {
        for entry in self.loans.iter().flatten().filter(|entry| !entry.has) {
            entry.wake();
        }
    }

    /// The 5 V are off, and everybody who needs them hears why.
    pub fn no_power(&mut self, why: Why) {
        for entry in self.loans.iter_mut().flatten().filter(|entry| entry.is_fed && entry.is_wanted()) {
            entry.lose(Lost::NoPower(why));
        }
        self.wake_waiting();
    }

    /// Who has one of these parts, or gets it next. Who is only behind does not count.
    pub fn user(&self, parts: Parts) -> Option<&N> {
        let entries = self.loans.iter().flatten();
        let mut users = entries.filter(|entry| entry.is_wanted() && entry.manner != Manner::Behind);
        users.find(|entry| entry.keeps().meets(parts)).map(|entry| &entry.by)
    }
}

impl<N, const PLACES: usize> Default for Lending<N, PLACES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<N> Entry<N> {
    const fn is_wanted(&self) -> bool {
        !self.is_over && self.lost.is_none()
    }

    /// What nobody else can have while this is here.
    const fn keeps(&self) -> Parts {
        if self.is_over { self.out } else { self.parts.and(self.out) }
    }

    /// Who comes first of those that wait for the same.
    const fn turn(&self) -> (bool, u32) {
        (matches!(self.manner, Manner::Behind), self.number)
    }

    fn wakes(&mut self, waker: Option<&Waker>) {
        match (&mut self.waker, waker) {
            (_, None) => {}
            (Some(old), Some(waker)) => old.clone_from(waker),
            (none, Some(waker)) => *none = Some(waker.clone()),
        }
    }

    fn wake(&self) {
        if let Some(waker) = &self.waker {
            waker.wake_by_ref();
        }
    }

    fn lose(&mut self, why: Lost) {
        self.lost = Some(why);
        self.wake();
    }
}
