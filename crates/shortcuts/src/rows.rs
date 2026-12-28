// SPDX-License-Identifier: GPL-3.0-only

//! A list as it is changed: which rows it has and where each one is written, and none of the paths, because two
//! hundred of them would be 51 KB.

use oxiflipper_ui::{Edit, Favorites};

/// Where the line of a row is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    /// In our file, so many bytes from its start.
    Ours(u32),
    /// In that of the other firmware.
    Theirs(u32),
    /// Nowhere yet: it is one of those that the menu comes with.
    First(u8),
    /// Nowhere yet: the person just added it.
    New,
}

/// Two lists of two hundred of these are in memory while a file is read, so all but the id is in one number: where the line
/// is in the lowest 29 bits, in which file in the next two, and whether it is shared in the last one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    /// See [`Target::id`](oxiflipper_ui::Target::id).
    pub id: u32,
    place: u32,
}

impl Row {
    /// No list is that long.
    const LAST: u32 = (1 << 29) - 1;
    const SHARED: u32 = 1 << 31;

    /// It is shared when the other firmware has words for it, so its file has it too.
    pub fn new(id: u32, at: At, is_shared: bool) -> Self {
        let (file, offset) = match at {
            At::Ours(offset) => (0, offset),
            At::Theirs(offset) => (1, offset),
            At::First(at) => (2, at.into()),
            At::New => (3, 0),
        };
        Self { id, place: offset.min(Self::LAST) | file << 29 | if is_shared { Self::SHARED } else { 0 } }
    }

    pub fn at(self) -> At {
        let offset = self.place & Self::LAST;
        match self.place >> 29 & 3 {
            0 => At::Ours(offset),
            1 => At::Theirs(offset),
            2 => At::First(offset as u8),
            _ => At::New,
        }
    }

    pub const fn is_shared(self) -> bool {
        self.place & Self::SHARED != 0
    }
}

pub const MOST: usize = Favorites::MOST;

#[derive(Clone)]
pub struct Rows {
    rows: [Row; MOST],
    count: usize,
    /// There are more in the files.
    is_cut: bool,
}

impl Default for Rows {
    fn default() -> Self {
        Self { rows: [Row { id: 0, place: 0 }; MOST], count: 0, is_cut: false }
    }
}

impl Rows {
    pub fn all(&self) -> &[Row] {
        &self.rows[..self.count]
    }

    fn has(&self, id: u32) -> bool {
        self.all().iter().any(|row| row.id == id)
    }

    /// Whether these are not all that the files have. A list like that is only shown, and never written.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    /// At the end, unless it is there or there is no more room.
    pub fn push(&mut self, row: Row) {
        if self.has(row.id) {
            return;
        }
        match self.rows.get_mut(self.count) {
            Some(place) => {
                *place = row;
                self.count += 1;
            }
            None => self.is_cut = true,
        }
    }

    fn ids(&self) -> impl Iterator<Item = u32> {
        self.all().iter().map(|row| row.id)
    }

    /// Whether both have the same rows in the same order.
    pub fn is_like(&self, other: &Self) -> bool {
        self.ids().eq(other.ids())
    }

    fn shared(&self) -> impl Iterator<Item = u32> {
        self.all().iter().filter(|row| row.is_shared()).map(|row| row.id)
    }

    /// What is in the list now that the other firmware changed its file. Its order counts for what it knows, and what it
    /// does not have any more is gone. Each of ours, which it cannot know, stays after the row that it was after.
    pub fn after(&self, theirs: &Self) -> Self {
        if self.shared().eq(theirs.ids()) {
            return self.clone();
        }
        let mut all = Self { is_cut: self.is_cut || theirs.is_cut, ..Self::default() };
        self.follow(None, theirs, &mut all);
        for row in theirs.all() {
            all.push(self.all().iter().find(|ours| ours.id == row.id).copied().unwrap_or(*row));
            self.follow(Some(row.id), theirs, &mut all);
        }
        all
    }

    /// Those of ours that were after this one, with nothing between them that is still there.
    fn follow(&self, id: Option<u32>, theirs: &Self, all: &mut Self) {
        let mut before = None;
        for row in self.all() {
            if row.is_shared() {
                before = if theirs.has(row.id) { Some(row.id) } else { before };
            } else if before == id {
                all.push(*row);
            }
        }
    }

    /// Whether the file of the other firmware is another one after this edit.
    pub fn edit_is_shared(&self, edit: &Edit, added: Option<Row>) -> bool {
        let is_shared = |at: usize| self.all().get(at).is_some_and(|row| row.is_shared());
        match *edit {
            Edit::Add { .. } => added.is_some_and(Row::is_shared),
            Edit::Remove { at } => is_shared(at),
            Edit::Shift { from, to } => {
                let mut others = (from.min(to)..=from.max(to)).filter(|at| *at != from);
                is_shared(from) && others.any(is_shared)
            }
            Edit::Moved { .. } | Edit::Reset => true,
        }
    }

    /// Does the same to these as was done on the device. What was added has the id that is given with it.
    pub fn edit(&mut self, edit: &Edit, added: Option<Row>) {
        match *edit {
            Edit::Add { at, .. } => {
                if let Some(row) = added.filter(|row| self.count < MOST && !self.has(row.id)) {
                    let at = at.min(self.count);
                    self.rows[self.count] = row;
                    self.count += 1;
                    self.rows[at..self.count].rotate_right(1);
                }
            }
            Edit::Remove { at } if at < self.count => {
                self.rows[at..self.count].rotate_left(1);
                self.count -= 1;
            }
            Edit::Shift { from, to } if from.max(to) < self.count => {
                if from < to {
                    self.rows[from..=to].rotate_left(1);
                } else {
                    self.rows[to..=from].rotate_right(1);
                }
            }
            // The paths are written anew on the way, and a reset has other rows.
            Edit::Remove { .. } | Edit::Shift { .. } | Edit::Moved { .. } | Edit::Reset => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(all: &[(u32, bool)]) -> Rows {
        let mut rows = Rows::default();
        all.iter().for_each(|(id, is_shared)| rows.push(Row::new(*id, At::New, *is_shared)));
        rows
    }

    #[test]
    fn a_row_that_only_we_know_stays_after_the_one_it_was_after() {
        let ours = rows(&[(90, false), (1, true), (91, false), (2, true), (92, false), (3, true)]);
        let after = |theirs: &[u32]| {
            let theirs: Vec<_> = theirs.iter().map(|id| (*id, true)).collect();
            ours.after(&rows(&theirs)).ids().collect::<Vec<_>>()
        };
        assert_eq!(after(&[1, 2, 3]), [90, 1, 91, 2, 92, 3]);
        assert_eq!(after(&[3, 2, 1, 4]), [90, 3, 2, 92, 1, 91, 4]);
        assert_eq!(after(&[1, 3]), [90, 1, 91, 92, 3], "2 is gone, and what was after it is not");
        assert_eq!(after(&[]), [90, 91, 92]);
    }

    extern crate std;
    use std::vec::Vec;
}
