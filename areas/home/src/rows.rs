// SPDX-License-Identifier: GPL-3.0-only

//! The part of a long list that is in memory: the rows around the selected one.

use core::ops::Range;

use oxiflipper_design::{Label, Line, Name, Row, Text};
use oxiflipper_ports::mods::{Dots, ModName, picture};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{List, icon, label};
use oxiflipper_ui::{Language, Stays, Target};

use crate::work::{Edge, Look, Part, Shelf, Side};

/// So many rows are read at once. It is more than the display ever shows, so the next one is there when a key goes to it.
/// A page of the main menu has as many, in the style that shows the most.
pub const WINDOW: usize = 18;
/// The most that a list shows at once, held upright.
const SEEN: usize = 8;
/// For the letters and the pictures of all of them. Those that a list shows always fit, however long their paths are, and all of a window do
/// with paths of an ordinary length.
const BYTES: usize = SEEN * 256;

/// A row, as whoever shows it takes it out of the [`Window`].
pub struct Entry {
    pub target: Target,
    /// Its file is still on the card.
    pub is_there: bool,
    /// Of a mod, once somebody said it.
    pub its: Option<Its>,
}

impl Entry {
    /// Something of the firmware itself, which is always there.
    pub const fn ours(target: Target) -> Self {
        Self { target, is_there: true, its: None }
    }

    pub fn name(&self, language: Language) -> Label<'_> {
        self.its.as_ref().map_or_else(|| label(&self.target, language), |its| Name(its.name.as_str()).into())
    }

    /// With the picture that it brought, or the icon of its kind.
    pub fn show(&self, row: Row<'_>, show: &mut dyn FnMut(Row<'_>)) {
        match picture(self.its.as_ref().and_then(|its| its.icon.as_ref())) {
            Some(picture) => show(row.picture(&picture)),
            None => show(row.icon(icon(&self.target))),
        }
    }
}

/// What a mod says of itself: its name, and the picture that it brought.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Its {
    pub name: ModName,
    pub icon: Option<Dots>,
}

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

/// A row, without its bytes.
#[derive(Clone, Copy, Stays)]
struct Slot {
    index: u32,
    /// Of the path or the name that leads to it.
    length: u16,
    /// Of what a mod is called. It comes after that, and its picture after both.
    named: u8,
    has_icon: bool,
    kind: Kind,
    /// Its file is still on the card.
    is_there: bool,
}

impl Slot {
    fn bytes(&self) -> usize {
        usize::from(self.length) + usize::from(self.named) + if self.has_icon { size_of::<Dots>() } else { 0 }
    }
}

/// The rows themselves, in no order. The bytes of each are after those of the one before it.
#[derive(Stays)]
pub struct Window {
    slots: [Slot; WINDOW],
    count: usize,
    bytes: [u8; BYTES],
}

impl Window {
    pub const fn new() -> Self {
        let none = Slot { index: 0, length: 0, named: 0, has_icon: false, kind: Kind::Thing, is_there: false };
        Self { slots: [none; WINDOW], count: 0, bytes: [0; BYTES] }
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
        self.slots().take(place).map(Slot::bytes).sum()
    }

    fn part(&self, start: usize, length: usize) -> &[u8] {
        self.bytes.get(start..start + length).unwrap_or_default()
    }

    /// What leads to the row that is in this place.
    fn text(&self, place: usize) -> &str {
        let length = self.slots.get(place).map_or(0, |slot| slot.length.into());
        core::str::from_utf8(self.part(self.start(place), length)).unwrap_or_default()
    }

    fn its(&self, place: usize) -> Option<Its> {
        let slot = self.slots.get(place).filter(|slot| slot.named > 0)?;
        let start = self.start(place) + usize::from(slot.length);
        let name = core::str::from_utf8(self.part(start, slot.named.into())).unwrap_or_default();
        let dots = self.part(start + usize::from(slot.named), size_of::<Dots>());
        let icon = if slot.has_icon { dots.try_into().ok() } else { None };
        Some(Its { name: Text::of(name), icon })
    }

    pub fn get(&self, index: usize) -> Option<Entry> {
        let place = self.place(index)?;
        let slot = self.slots[place];
        Some(Entry { target: slot.kind.target(self.text(place)), is_there: slot.is_there, its: self.its(place) })
    }

    fn has(&self, index: usize) -> bool {
        self.place(index).is_some()
    }

    fn indexes(&self) -> impl Iterator<Item = usize> {
        self.slots().map(|slot| slot.index as usize)
    }

    fn drop_row(&mut self, place: usize) {
        let (start, end) = (self.start(place), self.start(self.count));
        let after = start + self.slots[place].bytes();
        self.bytes.copy_within(after..end, start);
        self.slots.copy_within(place + 1..self.count, place);
        self.count -= 1;
    }

    fn add(&mut self, slot: Slot, text: &str) {
        let end = self.start(self.count);
        if let (Some(place), Some(free)) = (self.slots.get_mut(self.count), self.bytes.get_mut(end..end + text.len())) {
            *place = slot;
            free.copy_from_slice(text.as_bytes());
            self.count += 1;
        }
    }

    /// What a mod says of itself takes the place of what it said before. Without room for it the row stays as it is.
    pub fn put_its(&mut self, index: usize, new: &Its) {
        let Some(place) = self.place(index).filter(|place| self.slots[*place].kind == Kind::Mod) else { return };
        let (slot, name) = (self.slots[place], new.name.as_str().as_bytes());
        let from = self.start(place) + usize::from(slot.length);
        let (after, end) = (self.start(place) + slot.bytes(), self.start(self.count));
        let dots = new.icon.as_ref().map_or(&[][..], |icon| icon);
        let to = from + name.len() + dots.len();
        let Ok(named) = u8::try_from(name.len()) else { return };
        if to + (end - after) > BYTES {
            return;
        }
        self.bytes.copy_within(after..end, to);
        self.bytes[from..from + name.len()].copy_from_slice(name);
        self.bytes[from + name.len()..to].copy_from_slice(dots);
        self.slots[place] = Slot { named, has_icon: new.icon.is_some(), ..slot };
    }

    fn keep_before(&mut self, count: usize) {
        for place in (0..self.count).rev() {
            if self.slots[place].index as usize >= count {
                self.drop_row(place);
            }
        }
    }

    /// The row goes to another place, and those in between make room for it.
    fn shift(&mut self, from: usize, to: usize) {
        for slot in self.slots.iter_mut().take(self.count) {
            slot.index = match slot.index as usize {
                index if index == from => to,
                index if from < index && index <= to => index - 1,
                index if to <= index && index < from => index + 1,
                index => index,
            } as u32;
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
    /// Those around one file are read first, wherever it is in the list.
    pub seeks: bool,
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
            let has_letters = window.start(window.count) + text.len() <= BYTES;
            if has_letters && window.count < WINDOW {
                break;
            }
            self.lacks_room |= !has_letters;
            let farthest = (0..window.count).max_by_key(|place| far(window.slots[*place].index as usize));
            match farthest {
                Some(place) if far(window.slots[place].index as usize) > far(index) => window.drop_row(place),
                _ => return true,
            }
        }
        let slot = Slot { index: index as u32, length: text.len() as u16, named: 0, has_icon: false, kind, is_there };
        window.add(slot, text);
        true
    }

    /// They stay until those of now are there, so nothing goes away and comes back in the meantime.
    pub fn read_again(&mut self) {
        (self.is_stale, self.asked, self.waits) = (true, None, false);
    }

    /// The person put one more at the end, which is in sight at once.
    pub fn add(&mut self, window: &mut Window, index: usize, target: &Target) {
        self.count = Some(index + 1);
        self.put(window, index, (target, true), index);
        self.read_again();
    }

    /// The person carried this row to another place. It and those in between are in sight there at once.
    pub fn shift(&mut self, window: &mut Window, from: usize, to: usize) {
        window.shift(from, to);
        self.read_again();
    }

    pub fn begins(&mut self, from: usize) {
        (self.asked, self.lacks_room) = (Some(from), false);
    }

    pub fn is_read(&mut self, window: &mut Window, count: usize) {
        (self.count, self.problem) = (Some(count), None);
        window.keep_before(count);
    }

    pub fn is_over(&mut self, problem: Option<ProblemCode>) {
        (self.is_stale, self.asked, self.seeks, self.waits) = (false, None, false, problem.is_some());
        self.problem = problem.or(self.problem);
    }

    /// What is to be read for the person who is on this row of a list.
    pub fn work(&self, window: Option<&Window>, source: Source, selected: usize) -> Option<Look> {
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
    ) -> Option<Look> {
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
            Source::List(list) => Look::List { list, from },
            Source::Shelf(shelf) => {
                let edge = window.map_or(Edge::First, |window| self.edge(window, from, count));
                Look::Files(Part { shelf, from, edge })
            }
        })
    }

    /// Of the rows that are there, the one from which the part that begins at `from` is found.
    fn edge(&self, window: &Window, from: usize, count: usize) -> Edge {
        if from == 0 {
            return Edge::First;
        }
        let end = from + WINDOW;
        if end >= count {
            return Edge::Last;
        }
        let (mut first, mut last, mut before, mut after) = (None, None, None, None);
        for index in window.indexes() {
            if index < from {
                before = before.max(Some(index));
            } else if index < end {
                first = Some(first.map_or(index, |first: usize| first.min(index)));
                last = last.max(Some(index));
            } else {
                after = Some(after.map_or(index, |after: usize| after.min(index)));
            }
        }
        let nearest = match (first, before, after, last) {
            (Some(first), ..) if self.is_stale => Some((Side::From, first)),
            (_, Some(before), ..) => Some((Side::After, before)),
            (_, _, Some(after), _) => Some((Side::Before, after)),
            // Long paths left room for only a few, and all of them are in this part. It begins or ends with one of them.
            (Some(first), ..) if first <= from + (WINDOW - SEEN) / 2 => Some((Side::From, first)),
            (.., last) => last.map(|last| (Side::Before, last)),
        };
        match nearest.and_then(|(side, index)| Some((side, window.get(index)?))) {
            Some((side, entry)) => Edge::At(side, entry.target),
            None => Edge::First,
        }
    }
}
