// SPDX-License-Identifier: GPL-3.0-only

//! A list of things as the person goes through it. Only a part of it is at hand, and the next one comes before they get
//! there.

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Stays;

use crate::{
    rows::{Row, Rows},
    work::Found,
};

/// What the things in it are for.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Kind {
    Browse,
    /// For another area.
    Pick,
    /// Where something goes.
    Place(Act),
    Trash,
    /// What a search found.
    Results,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Act {
    Copy,
    Move,
    Unpack,
}

/// Which part of it is to be read.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Seek {
    /// A search begins.
    Start,
    End,
    /// What a search found is there again, on this row.
    Row(usize),
    /// Around the name that is marked.
    Mark,
}

#[derive(Stays)]
pub struct List {
    pub kind: Kind,
    pub rows: Rows,
    /// Those that still come would leave a gap.
    pub is_full: bool,
    /// Which one of all the first of the rows is.
    pub first: usize,
    pub total: usize,
    /// Among all that is on the screen, which has rows of ours before and after the things.
    pub selected: usize,
    /// It is being read.
    pub seek: Option<Seek>,
    /// The person saw it already.
    pub was_there: bool,
    /// How many things the card showed until now.
    pub seen: u32,
    /// Where the place is that was looked for.
    pub at: usize,
    pub bytes: u64,
    /// There is more than what fits.
    pub is_cut: bool,
    /// Why a search did not get to its end.
    pub failed: Option<ProblemCode>,
}

/// What is on a row.
pub enum On<'a> {
    /// Ours, before the things.
    Front,
    Thing(Row<'a>),
    /// It comes in a moment.
    Unread,
    /// Ours, after the things.
    Last,
}

/// More rows than the display shows, whichever way it is held.
const LONG: usize = 8;
/// Nearer than this to the end of what is at hand, the next part is read. Left and Right go over five rows.
const NEAR: usize = 5;

impl List {
    pub fn new(kind: Kind, seek: Seek) -> Self {
        Self {
            kind,
            rows: Rows::default(),
            is_full: false,
            first: 0,
            total: 0,
            selected: 0,
            seek: Some(seek),
            was_there: false,
            seen: 0,
            at: 0,
            bytes: 0,
            is_cut: false,
            failed: None,
        }
    }

    pub fn is_searching(&self) -> bool {
        self.kind == Kind::Results && self.seek.is_some()
    }

    /// How many rows are after the things.
    fn last(&self) -> usize {
        let has_things = self.total > 0;
        match self.kind {
            Kind::Place(_) => 1,
            Kind::Browse | Kind::Trash => usize::from(has_things),
            Kind::Pick => 0,
            Kind::Results if self.is_searching() => 0,
            Kind::Results => usize::from(has_things),
        }
    }

    pub fn count(&self, front: usize) -> usize {
        front + self.total + self.last()
    }

    /// Whether the row after the things is far away.
    pub const fn is_long(&self) -> bool {
        self.total > LONG
    }

    pub fn on(&self, front: usize, row: usize) -> On<'_> {
        let Some(at) = row.checked_sub(front) else { return On::Front };
        if at >= self.total {
            return On::Last;
        }
        at.checked_sub(self.first).and_then(|at| self.rows.get(at)).map_or(On::Unread, On::Thing)
    }

    /// Reads on when the selected row gets near the end of what is at hand.
    pub fn look(&mut self, front: usize) {
        if self.seek.is_some() || self.total <= self.rows.count() {
            return;
        }
        let row = self.selected.saturating_sub(front).min(self.total - 1);
        let end = self.first + self.rows.count();
        if row < self.first + NEAR && self.first > 0 || row + NEAR >= end && end < self.total {
            self.seek = Some(Seek::Row(row));
        }
    }

    /// The paths in the trash can be too long for all of a part of it. The one that was looked for is there in any case.
    fn keep(&mut self, row: Row<'_>) {
        // What a search finds has no places, so nothing is a gap there.
        while !self.is_full && !self.rows.push(row) && self.kind != Kind::Results {
            if self.rows.count() == 0 || self.first + self.rows.count() > self.at {
                self.is_full = true;
            } else {
                self.rows.remove(0);
                self.first += 1;
            }
        }
    }

    /// Says whether something is on the selected row now that was not.
    pub fn hear(&mut self, found: Found) -> bool {
        match found {
            Found::Window { first, total, at } => {
                self.rows.clear();
                (self.is_full, self.first, self.total, self.at) = (false, first, total, at);
            }
            Found::Row { name, is_folder, id } => {
                self.keep(Row { name: name.as_str(), is_folder, id });
                if self.kind == Kind::Results {
                    self.total = self.rows.count();
                    return self.total == 1;
                }
            }
            Found::Trash { bytes, .. } => self.bytes = bytes,
            Found::More => self.is_cut = true,
            _ => {}
        }
        false
    }

    /// It was read. Says whether the person sees it for the first time.
    pub fn is_over(&mut self, front: usize) -> bool {
        let seek = self.seek.take();
        if self.kind == Kind::Results && seek == Some(Seek::Start) {
            self.was_there = true;
            // There is nothing to choose from but our words.
            return self.total == 0;
        }
        if core::mem::replace(&mut self.was_there, true) {
            // The person may have gone further meanwhile.
            if matches!(self.on(front, self.selected), On::Unread) {
                self.look(front);
            }
            return false;
        }
        let of = |at: usize| front + at.min(self.total.saturating_sub(1));
        self.selected = match seek {
            None | Some(Seek::Start) => 0,
            Some(Seek::End) => self.count(front),
            Some(Seek::Row(row)) if self.kind == Kind::Results => row,
            // It may have been the row after the things.
            Some(Seek::Row(row)) if row >= self.total => front + row,
            Some(Seek::Row(_) | Seek::Mark) => of(self.at),
        }
        .min(self.count(front).saturating_sub(1));
        true
    }
}
