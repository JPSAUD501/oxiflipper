// SPDX-License-Identifier: GPL-3.0-only

//! The part of a long list that is in memory: the rows around the selected one.

use core::ops::Range;

use oxiflipper_design::Text;
use oxiflipper_ports::mods::{Dots, ModName};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::List;
use oxiflipper_ui::{Stays, Target};

use crate::work::{Edge, Shelf, Work};

/// So many rows are read at once. It is more than the display ever shows, so the next one is there when a key goes to it.
/// A page of the main menu has as many, in the style that shows the most.
pub const WINDOW: usize = 18;
/// The most that a list shows at once, held upright.
const SEEN: usize = 8;

#[derive(Stays)]
pub struct Entry {
    pub index: usize,
    thing: Thing,
    /// Its file is still on the card.
    pub is_there: bool,
}

/// What a mod says of itself, in the place of the path that another thing has. So a row with it takes no more room.
///
/// Which of the two it is takes one byte, and a row that is not there is another value of it. So [`Rows`] is empty when all
/// of its bytes are that one, and the compiler makes it where it stays. With more bytes it makes all of them on the stack.
#[derive(Stays)]
#[repr(u8)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
enum Thing {
    Mod(Text<32>, Option<Its>),
    Other(Target),
}

/// The name of a mod, and the picture that it brought.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Its {
    pub name: ModName,
    pub icon: Option<Dots>,
}

impl Entry {
    pub fn new(index: usize, target: Target, is_there: bool) -> Self {
        let thing = match target {
            Target::Mod(id) => Thing::Mod(id, None),
            target => Thing::Other(target),
        };
        Self { index, thing, is_there }
    }

    pub fn target(&self) -> Target {
        match &self.thing {
            Thing::Mod(id, _) => Target::Mod(id.clone()),
            Thing::Other(target) => target.clone(),
        }
    }

    /// Of a mod, once somebody said it.
    pub const fn its(&self) -> Option<&Its> {
        if let Thing::Mod(_, its) = &self.thing { its.as_ref() } else { None }
    }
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
    pub fn put(&mut self, mut entry: Entry) -> bool {
        let is_same = match (self.get(entry.index).map(|old| &old.thing), &mut entry.thing) {
            // Its picture stays until the one of now is there.
            (Some(Thing::Mod(old, had)), Thing::Mod(id, its)) if old == id => {
                its.clone_from(had);
                true
            }
            (Some(Thing::Other(old)), Thing::Other(target)) => old == target,
            _ => false,
        };
        let place = entry.index % WINDOW;
        self.entries[place] = Some(entry);
        !is_same
    }

    pub fn put_its(&mut self, index: usize, new: Its) {
        let entry = self.entries[index % WINDOW].as_mut().filter(|entry| entry.index == index);
        if let Some(Entry { thing: Thing::Mod(_, its), .. }) = entry {
            *its = Some(new);
        }
    }

    /// They stay until those of now are there, so nothing goes away and comes back in the meantime.
    pub fn read_again(&mut self) {
        (self.is_stale, self.asked, self.waits) = (true, None, false);
    }

    /// The person put one more at the end, which is in sight at once.
    pub fn add(&mut self, entry: Entry) {
        self.count = Some(entry.index + 1);
        self.put(entry);
        self.read_again();
    }

    /// The person carried this row to another place. It and those in between are in sight there at once.
    pub fn shift(&mut self, from: usize, to: usize) {
        let carried = self.take(from);
        if from < to {
            (from..to).for_each(|index| self.carry(index + 1, index));
        } else {
            (to..from).rev().for_each(|index| self.carry(index, index + 1));
        }
        if let Some(entry) = carried {
            self.put(Entry { index: to, ..entry });
        }
        self.read_again();
    }

    fn take(&mut self, index: usize) -> Option<Entry> {
        self.entries[index % WINDOW].take_if(|entry| entry.index == index)
    }

    fn carry(&mut self, from: usize, to: usize) {
        if let Some(entry) = self.take(from) {
            self.put(Entry { index: to, ..entry });
        }
    }

    /// Nothing is known any more. It is done where they are, because all of them are too large for the stack.
    pub fn clear(&mut self) {
        self.entries.iter_mut().for_each(|entry| *entry = None);
        (self.count, self.is_stale, self.asked, self.problem, self.waits) = (None, false, None, None, false);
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

    /// What is to be read for the person who is on this row of a list.
    pub fn work(&self, source: Source, selected: usize) -> Option<Work> {
        let first = selected.saturating_sub(SEEN / 2).min(self.count.unwrap_or(0).saturating_sub(SEEN));
        self.work_to_see(source, first..first + SEEN)
    }

    /// The same for whoever shows these rows. They are never more than [`WINDOW`].
    pub fn work_to_see(&self, source: Source, seen: Range<usize>) -> Option<Work> {
        if self.asked.is_some() || self.waits {
            return self.asked.clone();
        }
        let count = self.count.unwrap_or(0);
        let seen = seen.start.min(count)..seen.end.min(count);
        if self.count.is_some() && !self.is_stale && seen.clone().all(|index| self.get(index).is_some()) {
            return None;
        }
        let around = WINDOW.saturating_sub(seen.len()) / 2;
        let from = seen.start.saturating_sub(around).min(count.saturating_sub(WINDOW));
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
        let target = Entry::target;
        let entries = || self.entries.iter().flatten();
        let within = entries().filter(|entry| (from..from + WINDOW).contains(&entry.index));
        if self.is_stale
            && let Some(first) = within.min_by_key(|entry| entry.index).map(target)
        {
            return Edge::From(first);
        }
        let before = entries().filter(|entry| entry.index < from).max_by_key(|entry| entry.index);
        let after = entries().filter(|entry| entry.index >= from + WINDOW).min_by_key(|entry| entry.index);
        match (before.map(target), after.map(target)) {
            (Some(target), _) => Edge::After(target),
            (None, Some(target)) => Edge::Before(target),
            (None, None) => Edge::First,
        }
    }
}
