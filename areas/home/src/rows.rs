// SPDX-License-Identifier: GPL-3.0-only

//! The part of a long list that is in memory: the rows around the selected one.

use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::List;
use oxiflipper_ui::{Stays, Target};

use crate::work::{Edge, Shelf, Work};

/// So many rows are read at once. It is more than the display ever shows, so the next one is there when a key goes to it.
pub const WINDOW: usize = 12;
/// The most that a list shows at once, held upright.
const SEEN: usize = 8;

#[derive(Stays)]
pub struct Entry {
    pub index: usize,
    pub target: Target,
    /// Its file is still on the card.
    pub is_there: bool,
}

/// What a tab has that is read from the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    List(List),
    Shelf(Shelf),
}

#[derive(Stays)]
pub struct Rows {
    /// Each one is where the rest of its index by [`WINDOW`] says, so a row stays there while others come.
    entries: [Option<Entry>; WINDOW],
    /// Nobody knows it before the list was read to its end.
    pub count: Option<usize>,
    /// Something may have changed since they were read.
    is_stale: bool,
    /// The work that goes on. It stays the same one while the person goes to other rows.
    asked: Option<Work>,
    /// Why the last work ended, until one goes well.
    pub problem: Option<ProblemCode>,
    /// Nothing is tried again before [`Rows::read_again`].
    waits: bool,
}

impl Default for Rows {
    fn default() -> Self {
        let entries = [const { None }; WINDOW];
        Self { entries, count: None, is_stale: false, asked: None, problem: None, waits: false }
    }
}

impl Rows {
    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.entries[index % WINDOW].as_ref().filter(|entry| entry.index == index)
    }

    /// Says whether another thing is in the place of the one that was there.
    pub fn put(&mut self, entry: Entry) -> bool {
        let is_same = self.get(entry.index).is_some_and(|old| old.target == entry.target);
        let place = entry.index % WINDOW;
        self.entries[place] = Some(entry);
        !is_same
    }

    /// They stay until those of now are there, so nothing goes away and comes back in the meantime.
    pub fn read_again(&mut self) {
        (self.is_stale, self.asked, self.waits) = (true, None, false);
    }

    /// The rows around this file are read first, and [`Rows::is_sought`] says which one it is.
    pub fn seek(&mut self, shelf: Shelf, path: Line) {
        self.asked = Some(Work::Files { shelf, from: Edge::From(path) });
    }

    /// It is told before how many there are, which nobody knows yet when a file is sought.
    pub fn is_sought(&self, target: &Target) -> bool {
        let Some(Work::Files { from: Edge::From(path), .. }) = &self.asked else { return false };
        self.count.is_none() && matches!(target, Target::Thing(thing) if thing == path)
    }

    pub fn begins(&mut self, work: &Work) {
        self.asked = Some(work.clone());
    }

    pub fn is_read(&mut self, count: usize) {
        (self.count, self.problem) = (Some(count), None);
        for entry in &mut self.entries {
            *entry = entry.take().filter(|entry| entry.index < count);
        }
    }

    pub fn is_over(&mut self, problem: Option<ProblemCode>) {
        (self.is_stale, self.asked, self.waits) = (false, None, problem.is_some());
        self.problem = problem.or(self.problem);
    }

    /// What is to be read for the person who is on this row.
    pub fn work(&self, source: Source, selected: usize) -> Option<Work> {
        if self.asked.is_some() || self.waits {
            return self.asked.clone();
        }
        let count = self.count.unwrap_or(0);
        let first = |room: usize| selected.saturating_sub(room / 2).min(count.saturating_sub(room));
        let seen = first(SEEN)..(first(SEEN) + SEEN).min(count);
        if self.count.is_some() && !self.is_stale && seen.clone().all(|index| self.get(index).is_some()) {
            return None;
        }
        let from = first(WINDOW);
        Some(match source {
            Source::List(list) => Work::Rows { list, from },
            Source::Shelf(shelf) => Work::Files { shelf, from: self.edge(from, count) },
        })
    }

    fn edge(&self, from: usize, count: usize) -> Edge {
        if from == 0 {
            return Edge::First;
        }
        if from + WINDOW >= count {
            return Edge::Last;
        }
        let path = |entry: &Entry| match &entry.target {
            Target::Thing(path) => Some(path.clone()),
            _ => None,
        };
        let entries = || self.entries.iter().flatten();
        let within = entries().filter(|entry| (from..from + WINDOW).contains(&entry.index));
        if self.is_stale
            && let Some(path) = within.min_by_key(|entry| entry.index).and_then(path)
        {
            return Edge::From(path);
        }
        let before = entries().filter(|entry| entry.index < from).max_by_key(|entry| entry.index);
        let after = entries().filter(|entry| entry.index >= from + WINDOW).min_by_key(|entry| entry.index);
        match (before.and_then(path), after.and_then(path)) {
            (Some(path), _) => Edge::After(path),
            (None, Some(path)) => Edge::Before(path),
            (None, None) => Edge::First,
        }
    }
}
