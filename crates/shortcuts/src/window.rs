// SPDX-License-Identifier: GPL-3.0-only

//! The part of a long list that is in memory: the rows around the selected one. A hundred of them would be 26 KB.

use oxiflipper_ports::{Files, Folder};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;
use oxiflipper_ui::Target;

use crate::keep::{List, Reading};

/// So many rows are read at once. It is more than the display ever shows.
const WINDOW: usize = 10;
/// The most that a list shows at once, held upright.
const SEEN: usize = 8;
/// What a path on the card begins with.
const CARD: &str = "/ext/";

/// A row of the favorites or of the menu, as the file has it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub index: usize,
    pub target: Target,
    /// What it leads to is still on the card.
    pub is_there: bool,
}

/// What is to be read next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub list: List,
    /// The first row of it.
    pub from: usize,
    /// Another number after each change of the list, so that a reading from before it is not taken for one of now.
    round: u8,
}

pub struct Window {
    list: List,
    /// Each one is where the rest of its index by [`WINDOW`] says, so a row stays there while others come.
    entries: [Option<Entry>; WINDOW],
    /// Nobody knows it before the list was read.
    count: Option<usize>,
    /// It stays the same one while the person goes to other rows.
    asked: Option<Part>,
    round: u8,
    is_stale: bool,
    /// Why it was not read. It is not tried again before [`Window::read_again`].
    problem: Option<ProblemCode>,
}

impl Window {
    pub const fn new(list: List) -> Self {
        let entries = [const { None }; WINDOW];
        Self { list, entries, count: None, asked: None, round: 0, is_stale: false, problem: None }
    }

    pub const fn list(&self) -> List {
        self.list
    }

    pub const fn count(&self) -> Option<usize> {
        self.count
    }

    pub const fn problem(&self) -> Option<ProblemCode> {
        self.problem
    }

    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.entries[index % WINDOW].as_ref().filter(|entry| entry.index == index)
    }

    /// What to read for the person who is on this row, or nothing when all that the display can show is there.
    pub fn wants(&self, selected: usize) -> Option<Part> {
        if self.asked.is_some() || self.problem.is_some() {
            return self.asked;
        }
        let part = |from| Some(Part { list: self.list, from, round: self.round });
        let Some(count) = self.count else { return part(selected.saturating_sub(WINDOW / 2)) };
        let first = |room: usize| selected.saturating_sub(room / 2).min(count.saturating_sub(room));
        let has_all = (first(SEEN)..count).take(SEEN).all(|index| self.get(index).is_some());
        if has_all && !self.is_stale { None } else { part(first(WINDOW)) }
    }

    pub fn begins(&mut self, part: Part) {
        self.asked = Some(part);
    }

    pub fn put(&mut self, entry: Entry) {
        let place = entry.index % WINDOW;
        self.entries[place] = Some(entry);
    }

    /// All of the part is there, and the list has so many rows.
    pub fn is_read(&mut self, count: usize) {
        self.count = Some(count);
        for entry in &mut self.entries {
            *entry = entry.take().filter(|entry| entry.index < count);
        }
    }

    pub fn is_over(&mut self, problem: Option<ProblemCode>) {
        (self.asked, self.is_stale, self.problem) = (None, false, problem);
    }

    /// The rows stay until those of now are there, so nothing goes away and comes back in the meantime.
    pub fn read_again(&mut self) {
        (self.asked, self.is_stale, self.problem) = (None, true, None);
        self.round = self.round.wrapping_add(1);
    }

    /// Gives each row its place in the list as it is after a change, until it is read again.
    fn now(&mut self, count: usize, place: impl Fn(usize) -> Option<usize>) {
        self.read_again();
        self.count = Some(count);
        for mut entry in core::mem::replace(&mut self.entries, [const { None }; WINDOW]).into_iter().flatten() {
            if let Some(index) = place(entry.index) {
                entry.index = index;
                self.put(entry);
            }
        }
    }

    /// This one is new.
    pub fn added(&mut self, entry: Entry) {
        let at = entry.index;
        self.now(self.count.unwrap_or(0) + 1, |index| Some(if index < at { index } else { index + 1 }));
        self.put(entry);
    }

    pub fn removed(&mut self, at: usize) {
        self.now(self.count.unwrap_or(0).saturating_sub(1), |index| match index {
            _ if index < at => Some(index),
            _ if index == at => None,
            _ => Some(index - 1),
        });
    }

    /// The row was carried to that place.
    pub fn shifted(&mut self, from: usize, to: usize) {
        self.now(self.count.unwrap_or(0), |index| Some(place_after(from, to, index)));
    }
}

/// Where a row is after one was carried to another place.
const fn place_after(from: usize, to: usize, index: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

/// Which row is in this place while one is carried from there to here.
pub const fn row_at(from: usize, to: usize, place: usize) -> usize {
    place_after(to, from, place)
}

/// Gives the rows of a part, and says how many the list has. Whoever calls it does first what waits in
/// [`Favorites::next`](oxiflipper_ui::Favorites::next), or they are those from before the last change.
pub async fn read_part(files: &mut Files<'_>, part: Part, give: &mut dyn FnMut(Entry)) -> Result<usize, Error> {
    let mut reading = Reading::new(files, part.list).await?;
    let mut index = 0;
    while let Some((_, target)) = reading.next(files).await? {
        if (part.from..part.from + WINDOW).contains(&index) {
            let is_there = is_there(files, &target).await?;
            give(Entry { index, target, is_there });
        }
        index += 1;
    }
    Ok(index)
}

/// Whether a mod is there is for the list of mods to say, when it opens.
async fn is_there(files: &mut Files<'_>, target: &Target) -> Result<bool, Error> {
    let (Target::Thing(path) | Target::File(path) | Target::Folder(path)) = target else { return Ok(true) };
    let Some(Ok(path)) = path.as_str().strip_prefix(CARD).map(|path| Folder::CARD.path(path)) else { return Ok(false) };
    match files.stat(path).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound | Error::NotAFolder | Error::BadName) => Ok(false),
        Err(error) => Err(error),
    }
}
