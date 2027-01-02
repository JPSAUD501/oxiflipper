// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Poll, Waker};

use heapless::Vec;

use crate::{Parts, Why};

/// Who has each part of the header.
///
/// Whoever wants some asks for them, and hears at once whether they can have them. They have them as soon as whoever had
/// them before let go, which that one is told to do. What a job takes out of its loan, such as one pin, it can keep for
/// longer than the loan, and the next one waits for that too. So no part ever has two owners.
///
/// A job brings [`Parts::BROUGHT`] itself, because it has the turn of what they belong to. Who asks for them by name is
/// only written down, so that others see who has them.
///
/// One job has many loans, and its name is here once.
#[derive(Debug)]
pub struct Lending<N, const NAMES: usize, const PLACES: usize> {
    /// Nobody gets anything before the board gave the parts away.
    is_open: bool,
    /// What is out of what somebody brought.
    brought: Parts,
    next: u32,
    /// One that no loan has any more is there until another needs its place.
    names: [Option<N>; NAMES],
    loans: Vec<Entry, PLACES>,
}

#[derive(Debug)]
struct Entry {
    number: u32,
    parts: Parts,
    /// What the job took out of it, and out of what it brought, and still has.
    out: Parts,
    waker: Option<Waker>,
    /// Its place in the names.
    by: u8,
    manner: Manner,
    /// The parts are its own, and nobody else has any of them.
    has: bool,
    /// Nobody has this loan any more, and only what is out is not back yet.
    is_over: bool,
    is_fed: bool,
    lost: Option<Lost>,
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

impl<N: PartialEq, const NAMES: usize, const PLACES: usize> Lending<N, NAMES, PLACES> {
    pub const fn new() -> Self {
        Self { is_open: false, brought: Parts::NOTHING, next: 0, names: [const { None }; NAMES], loans: Vec::new() }
    }

    pub const fn open(&mut self) {
        self.is_open = true;
    }

    /// The number of the loan, or who has a part of it. That is nobody when there are too many loans or names. One that is fed is
    /// over with the 5 V.
    pub fn ask(&mut self, by: N, parts: Parts, manner: Manner, is_fed: bool) -> Result<u32, Option<&N>> {
        let refuses = |entry: &Entry| {
            manner == Manner::Asks && entry.is_wanted() && entry.manner != Manner::Behind && entry.keeps().meets(parts)
        };
        if let Some(place) = self.loans.iter().position(refuses) {
            return Err(self.loans.get(place).and_then(|entry| self.name(entry)));
        }
        if self.loans.is_full() || !self.is_open {
            return Err(None);
        }
        let by = self.place_of(by).ok_or(None)?;
        if manner != Manner::Behind {
            for entry in &mut self.loans {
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
        let entry = Entry {
            number,
            by,
            parts,
            out: Parts::NOTHING,
            waker: None,
            manner,
            has: false,
            is_over: false,
            is_fed,
            lost: None,
        };
        self.loans.push(entry).map_err(|_| None)?;
        Ok(number)
    }

    fn name(&self, entry: &Entry) -> Option<&N> {
        self.names.get(usize::from(entry.by))?.as_ref()
    }

    /// Where this name is, or is from now on.
    fn place_of(&mut self, name: N) -> Option<u8> {
        let is_used = |place: usize| self.loans.iter().any(|entry| usize::from(entry.by) == place);
        let known = self.names.iter().position(|known| known.as_ref() == Some(&name));
        let place = known.or_else(|| (0..NAMES).find(|place| !is_used(*place)))?;
        *self.names.get_mut(place)? = Some(name);
        Some(place as u8)
    }

    fn entry(&mut self, number: u32) -> Option<&mut Entry> {
        self.loans.iter_mut().find(|entry| entry.number == number)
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
        let goes_first = |other: &Entry| {
            other.number != number
                && other.keeps().meets(parts)
                && (other.has || other.is_over || (other.lost.is_none() && other.turn() < turn))
        };
        if self.loans.iter().any(goes_first) {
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
        while let Some(place) = self.loans.iter().position(|entry| entry.is_over && entry.out.is_empty()) {
            self.loans.swap_remove(place);
        }
        self.wake_waiting();
    }

    /// Somebody who was before them may be gone.
    fn wake_waiting(&self) {
        for entry in self.loans.iter().filter(|entry| !entry.has) {
            entry.wake();
        }
    }

    /// The 5 V are off, and everybody who needs them hears why.
    pub fn no_power(&mut self, why: Why) {
        for entry in self.loans.iter_mut().filter(|entry| entry.is_fed && entry.is_wanted()) {
            entry.lose(Lost::NoPower(why));
        }
        self.wake_waiting();
    }

    /// Who has one of these parts, or gets it next. Who is only behind does not count.
    pub fn user(&self, parts: Parts) -> Option<&N> {
        let entries = self.loans.iter();
        let mut users = entries.filter(|entry| entry.is_wanted() && entry.manner != Manner::Behind);
        users.find(|entry| entry.keeps().meets(parts)).and_then(|entry| self.name(entry))
    }
}

impl<N: PartialEq, const NAMES: usize, const PLACES: usize> Default for Lending<N, NAMES, PLACES> {
    fn default() -> Self {
        Self::new()
    }
}

impl Entry {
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
