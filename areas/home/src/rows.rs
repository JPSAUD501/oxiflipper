// SPDX-License-Identifier: GPL-3.0-only

//! The part of a long list that is in memory: the rows around the selected one.

use core::ops::Range;

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::List;
use oxiflipper_ui::{Stays, Target};

use crate::work::{Edge, Part, Shelf, Work};

/// So many rows are read at once. It is more than the display ever shows, so the next one is there when a key goes to it.
/// A page of the main menu has as many, in the style that shows the most.
pub const WINDOW: usize = 18;
/// The most that a list shows at once, held upright.
const SEEN: usize = 8;
/// For the letters of all of them. Those that a list shows always fit, however long their paths are, and all of a window do
/// with paths of an ordinary length.
const LETTERS: usize = SEEN * 256;

/// What a tab has that is read from the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    List(List),
    Shelf(Shelf),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Kind {
    Thing,
    Mod,
    File,
    Folder,
    Place,
    Action,
}

impl Kind {
    fn of(target: &Target) -> (Self, &str) {
        match target {
            Target::Thing(path) => (Self::Thing, path.as_str()),
            Target::Mod(name) => (Self::Mod, name.as_str()),
            Target::File(path) => (Self::File, path.as_str()),
            Target::Folder(path) => (Self::Folder, path.as_str()),
            Target::Place(name) => (Self::Place, name.as_str()),
            Target::Action(name) => (Self::Action, name.as_str()),
        }
    }

    fn target(self, text: &str) -> Target {
        match self {
            Self::Thing => Target::Thing(Line::of(text)),
            Self::Mod => Target::Mod(Text::of(text)),
            Self::File => Target::File(Line::of(text)),
            Self::Folder => Target::Folder(Line::of(text)),
            Self::Place => Target::Place(Text::of(text)),
            Self::Action => Target::Action(Text::of(text)),
        }
    }
}

/// A row, without its letters.
#[derive(Clone, Copy, Stays)]
struct Slot {
    index: u32,
    length: u16,
    kind: Kind,
    /// Its file is still on the card.
    is_there: bool,
}

/// The rows themselves, in no order. The letters of each are after those of the one before it.
#[derive(Stays)]
pub struct Window {
    slots: [Slot; WINDOW],
    count: usize,
    letters: [u8; LETTERS],
}

impl Window {
    pub const fn new() -> Self {
        let none = Slot { index: 0, length: 0, kind: Kind::Thing, is_there: false };
        Self { slots: [none; WINDOW], count: 0, letters: [0; LETTERS] }
    }

    pub const fn clear(&mut self) {
        self.count = 0;
    }

    fn slots(&self) -> impl Iterator<Item = &Slot> {
        self.slots.iter().take(self.count)
    }

    fn place(&self, index: usize) -> Option<usize> {
        self.slots().position(|slot| slot.index as usize == index)
    }

    fn start(&self, place: usize) -> usize {
        self.slots().take(place).map(|slot| usize::from(slot.length)).sum()
    }

    fn text(&self, place: usize) -> &str {
        let start = self.start(place);
        let letters = self.slots.get(place).and_then(|slot| self.letters.get(start..start + usize::from(slot.length)));
        letters.and_then(|letters| core::str::from_utf8(letters).ok()).unwrap_or_default()
    }

    /// The thing of a row, and whether its file is there.
    pub fn get(&self, index: usize) -> Option<(Target, bool)> {
        let place = self.place(index)?;
        let slot = self.slots[place];
        Some((slot.kind.target(self.text(place)), slot.is_there))
    }

    fn has(&self, index: usize) -> bool {
        self.place(index).is_some()
    }

    fn indexes(&self) -> impl Iterator<Item = usize> {
        self.slots().map(|slot| slot.index as usize)
    }

    fn drop_row(&mut self, place: usize) {
        let (start, end) = (self.start(place), self.start(self.count));
        let after = start + usize::from(self.slots[place].length);
        self.letters.copy_within(after..end, start);
        self.slots.copy_within(place + 1..self.count, place);
        self.count -= 1;
    }

    fn add(&mut self, slot: Slot, text: &str) {
        let end = self.start(self.count);
        if let (Some(place), Some(free)) =
            (self.slots.get_mut(self.count), self.letters.get_mut(end..end + usize::from(slot.length)))
        {
            *place = slot;
            free.copy_from_slice(text.as_bytes());
            self.count += 1;
        }
    }

    fn keep_before(&mut self, count: usize) {
        for place in (0..self.count).rev() {
            if self.slots[place].index as usize >= count {
                self.drop_row(place);
            }
        }
    }
}

/// What is known of the list, beside the rows in the [`Window`].
#[derive(Default, Stays)]
pub struct Rows {
    /// Nobody knows it before the list was read to its end.
    pub count: Option<usize>,
    /// Something may have changed since they were read.
    is_stale: bool,
    /// Where the work that goes on began. It stays the same one while the person goes to other rows.
    asked: Option<usize>,
    /// Some that were read had no room for their letters.
    lacks_room: bool,
    /// Why the last work ended, until one goes well.
    pub problem: Option<ProblemCode>,
    /// Nothing is tried again before [`Rows::read_again`].
    waits: bool,
}

impl Rows {
    /// Says whether another thing is in the place of the one that was there. When there is no room for all, those stay that
    /// are nearest to the row where the person is.
    pub fn put(&mut self, window: &mut Window, index: usize, (target, is_there): (&Target, bool), near: usize) -> bool {
        let (kind, text) = Kind::of(target);
        if let Some(place) = window.place(index) {
            let slot = &mut window.slots[place];
            slot.is_there = is_there;
            if slot.kind == kind && window.text(place) == text {
                return false;
            }
            window.drop_row(place);
        }
        let asked = self.asked;
        let far = |index: usize| {
            let is_asked = asked.is_none_or(|from| (from..from + WINDOW).contains(&index));
            (!is_asked, index.abs_diff(near), index)
        };
        loop {
            let has_letters = window.start(window.count) + text.len() <= LETTERS;
            if has_letters && window.count < WINDOW {
                break;
            }
            self.lacks_room |= !has_letters;
            match window.indexes().map(far).enumerate().max_by_key(|(_, far)| *far) {
                Some((place, farthest)) if farthest > far(index) => window.drop_row(place),
                _ => return true,
            }
        }
        window.add(Slot { index: index as u32, length: text.len() as u16, kind, is_there }, text);
        true
    }

    /// They stay until those of now are there, so nothing goes away and comes back in the meantime.
    pub fn read_again(&mut self) {
        (self.is_stale, self.asked, self.waits) = (true, None, false);
    }

    pub fn begins(&mut self, from: usize) {
        (self.asked, self.lacks_room) = (Some(from), false);
    }

    pub fn is_read(&mut self, window: &mut Window, count: usize) {
        (self.count, self.problem) = (Some(count), None);
        window.keep_before(count);
    }

    pub fn is_over(&mut self, problem: Option<ProblemCode>) {
        (self.is_stale, self.asked, self.waits) = (false, None, problem.is_some());
        self.problem = problem.or(self.problem);
    }

    /// What is to be read for the person who is on this row of a list.
    pub fn work(&self, window: Option<&Window>, source: Source, selected: usize) -> Option<Work> {
        let first = selected.saturating_sub(SEEN / 2).min(self.count.unwrap_or(0).saturating_sub(SEEN));
        self.work_to_see(window, source, first..first + SEEN, selected)
    }

    /// The same for whoever shows these rows. They are never more than [`WINDOW`].
    pub fn work_to_see(
        &self,
        window: Option<&Window>,
        source: Source,
        seen: Range<usize>,
        near: usize,
    ) -> Option<Work> {
        if self.waits {
            return None;
        }
        let count = self.count.unwrap_or(0);
        let from = match self.asked {
            Some(from) => from,
            None => {
                let mut seen = seen.start.min(count)..seen.end.min(count);
                let around = WINDOW.saturating_sub(seen.len()) / 2;
                let from = seen.start.saturating_sub(around).min(count.saturating_sub(WINDOW));
                if self.lacks_room {
                    seen = seen.start.max(near.saturating_sub(SEEN / 2))..seen.end.min(near + SEEN / 2);
                }
                let has = |index| window.is_some_and(|window| window.has(index));
                if self.count.is_some() && !self.is_stale && seen.clone().all(has) {
                    return None;
                }
                from
            }
        };
        Some(match source {
            Source::List(list) => Work::Rows { list, from },
            Source::Shelf(shelf) => {
                let edge = window.map_or(Edge::First, |window| self.edge(window, from, count));
                Work::Files(Part { shelf, from, edge })
            }
        })
    }

    fn edge(&self, window: &Window, from: usize, count: usize) -> Edge {
        if from == 0 {
            return Edge::First;
        }
        if from + WINDOW >= count {
            return Edge::Last;
        }
        let end = from + WINDOW;
        let within = || window.indexes().filter(|index| (from..end).contains(index));
        let path = |index: usize| match window.get(index) {
            Some((Target::Thing(path), _)) => Some(path),
            _ => None,
        };
        if self.is_stale
            && let Some(path) = within().min().and_then(path)
        {
            return Edge::From(path);
        }
        let before = window.indexes().filter(|index| *index < from).max();
        let after = window.indexes().filter(|index| *index >= end).min();
        if let Some(path) = before.and_then(path) {
            return Edge::After(path);
        }
        if let Some(path) = after.and_then(path) {
            return Edge::Before(path);
        }
        // Long paths left room for only a few, and all of them are in this part. It begins or ends with one of them.
        let (first, last) = (within().min(), within().max());
        match (first, last) {
            (Some(first), _) if first <= from + (WINDOW - SEEN) / 2 => path(first).map_or(Edge::First, Edge::From),
            (_, Some(last)) => path(last).map_or(Edge::First, Edge::Before),
            _ => Edge::First,
        }
    }
}
