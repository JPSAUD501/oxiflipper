// SPDX-License-Identifier: GPL-3.0-only

//! What was done from outside. It is the only trace that a person has of what an agent did while nobody looked.

use core::{iter, mem::MaybeUninit};

use oxiflipper_protocol::oxi::{Actor, HistoryReadResultEntry, ProblemCode};

use crate::{pairings::Who, room::fill, words::Words};

/// How many are in memory. The device can take each one to the card before it is gone.
pub(crate) const MOST: usize = 12;
/// How many go in one answer. `HistoryReadResult.entries` says the same.
pub(crate) const PAGE: usize = 6;

/// Something that was done from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// It only goes up, until the device starts again.
    pub number: u32,
    /// Goes up over all entries, when one is new, is done once more or went wrong.
    pub change: u32,
    /// When it was done last.
    pub at: u64,
    pub who: Who,
    /// The name of the operation, such as "storage.write".
    pub operation: &'static str,
    /// The end of what it acted on.
    pub target: Words<48>,
    /// How often it was done in a row.
    pub times: u32,
    pub problem: ProblemCode,
}

pub(crate) struct History<'a> {
    /// The oldest one is the first to go.
    entries: [&'a mut Option<Entry>; MOST],
    last: u32,
    last_change: u32,
}

impl<'a> History<'a> {
    pub fn new(places: &'a mut [MaybeUninit<Option<Entry>>; MOST]) -> Self {
        Self { entries: fill(places, || None), last: 0, last_change: 0 }
    }

    /// Writes down what is about to be done, and gives its number.
    pub fn add(&mut self, now: u64, who: Who, operation: &'static str, target: &str) -> u32 {
        let target = Words::end_of(target);
        self.last_change += 1;
        let change = self.last_change;
        let same = |entry: &&mut Entry| {
            let is_same = (entry.who, entry.operation, entry.target) == (who, operation, target);
            is_same && entry.problem == ProblemCode::None
        };
        if let Some(entry) = self.get(self.last).filter(same) {
            entry.times += 1;
            (entry.at, entry.change) = (now, change);
            return entry.number;
        }
        self.last += 1;
        let problem = ProblemCode::None;
        let entry = Entry { number: self.last, change, at: now, who, operation, target, times: 1, problem };
        *self.entries[self.last as usize % MOST] = Some(entry);
        self.last
    }

    pub fn went_wrong(&mut self, number: u32, problem: ProblemCode) {
        let change = self.last_change + 1;
        if let Some(entry) = self.get(number).filter(|entry| entry.problem != problem) {
            (entry.problem, entry.change) = (problem, change);
            self.last_change = change;
        }
    }

    fn get(&mut self, number: u32) -> Option<&mut Entry> {
        self.entries[number as usize % MOST].as_mut().filter(|entry| entry.number == number)
    }

    /// The ones that changed after a change, in the order in which they did.
    pub fn changed_after(&self, change: u32) -> impl Iterator<Item = &Entry> {
        let next = move |change| {
            let newer = self.entries.iter().filter_map(|entry| entry.as_ref()).filter(|entry| entry.change > change);
            newer.min_by_key(|entry| entry.change)
        };
        iter::successors(next(change), move |entry| next(entry.change))
    }

    /// The ones before a number, the last one first. 0 is for all of them.
    pub fn before(&self, number: u32) -> impl Iterator<Item = &Entry> {
        let end = if number == 0 { self.last } else { number.saturating_sub(1).min(self.last) };
        let numbers = (end.saturating_sub(MOST as u32) + 1..=end).rev();
        numbers
            .filter_map(|number| self.entries[number as usize % MOST].as_ref().filter(|entry| entry.number == number))
    }
}

pub(crate) fn as_message(entry: &Entry, now: u64) -> HistoryReadResultEntry<'_> {
    HistoryReadResultEntry {
        number: entry.number,
        ago_ms: ago(entry.at, now),
        by: Some(actor(&entry.who)),
        operation: entry.operation,
        target: entry.target.as_str(),
        times: entry.times,
        problem: entry.problem,
    }
}

pub(crate) fn actor(who: &Who) -> Actor<'_> {
    Actor { way: who.way, program: who.program.as_str() }
}

pub(crate) fn ago(at: u64, now: u64) -> u32 {
    u32::try_from(now.saturating_sub(at)).unwrap_or(u32::MAX)
}
