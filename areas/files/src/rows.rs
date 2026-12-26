// SPDX-License-Identifier: GPL-3.0-only

//! The part of a list that is at hand. A folder can have thousands of files and there is no heap, so only the rows around
//! the selected one are kept, and the others are read when the person gets near them.

use oxiflipper_ui::Stays;
use core::cmp::Ordering;

use oxiflipper_design::Line;
use oxiflipper_ui::settings::Order;

use crate::names::before;

/// How many rows there is room for, and how many bytes for all their names.
pub const MOST: usize = 48;
const NAMES: usize = 1536;

/// One thing in a list: its name, or its path in what a search found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row<'a> {
    pub name: &'a str,
    pub is_folder: bool,
    /// Its number in the trash, when it is there.
    pub id: u32,
}

#[derive(Clone, Copy, Default, Stays)]
struct Place {
    start: u16,
    length: u16,
    is_folder: bool,
    id: u32,
}

/// Rows that follow each other in a list.
#[derive(Stays)]
pub struct Rows {
    names: [u8; NAMES],
    used: usize,
    all: [Place; MOST],
    count: usize,
}

impl Default for Rows {
    fn default() -> Self {
        Self { names: [0; NAMES], used: 0, all: [Place::default(); MOST], count: 0 }
    }
}

impl Rows {
    pub const fn count(&self) -> usize {
        self.count
    }

    pub fn clear(&mut self) {
        (self.used, self.count) = (0, 0);
    }

    pub fn get(&self, at: usize) -> Option<Row<'_>> {
        let Place { start, length, is_folder, id } = *self.all[..self.count].get(at)?;
        let name = &self.names[start.into()..][..length.into()];
        Some(Row { name: str::from_utf8(name).unwrap_or_default(), is_folder, id })
    }

    fn has_room(&self, name: &str) -> bool {
        self.count < MOST && self.used + name.len() <= NAMES
    }

    /// Says whether there was room for it.
    pub fn insert(&mut self, at: usize, Row { name, is_folder, id }: Row<'_>) -> bool {
        if !self.has_room(name) {
            return false;
        }
        self.names[self.used..][..name.len()].copy_from_slice(name.as_bytes());
        self.all[at..=self.count].rotate_right(1);
        self.all[at] = Place { start: self.used as u16, length: name.len() as u16, is_folder, id };
        self.used += name.len();
        self.count += 1;
        true
    }

    pub fn push(&mut self, row: Row<'_>) -> bool {
        self.insert(self.count, row)
    }

    fn remove(&mut self, at: usize) {
        let Place { start, length, .. } = self.all[at];
        self.names.copy_within(usize::from(start + length)..self.used, start.into());
        self.used -= usize::from(length);
        self.all[at..self.count].rotate_left(1);
        self.count -= 1;
        for place in self.all[..self.count].iter_mut().filter(|place| place.start > start) {
            place.start -= length;
        }
    }
}

/// Where in a list to look.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
pub enum From {
    Start,
    End,
    Row(usize),
    /// Around this one, or where it would be when it is gone.
    Name {
        name: Line,
        is_folder: bool,
    },
}

/// Finds the rows around a place, while it sees all of the folder once in any order.
#[derive(Default, Stays)]
pub struct Window {
    pub rows: Rows,
    /// Nothing from these on is in the rows, so that they follow each other without a gap.
    low: Option<(Line, bool)>,
    high: Option<(Line, bool)>,
    /// How many there are before the place, in all and among the rows.
    before: usize,
    before_here: usize,
    pub total: usize,
}

impl Window {
    pub fn clear(&mut self) {
        self.rows.clear();
        (self.low, self.high, self.before, self.before_here, self.total) = (None, None, 0, 0, 0);
    }

    /// Which row of the whole list the first one is.
    pub const fn first(&self) -> usize {
        self.before - self.before_here
    }

    /// What is on this row of the whole list, if it is at hand.
    pub fn at_row(&self, row: usize) -> Option<Row<'_>> {
        self.rows.get(row.checked_sub(self.first())?)
    }

    /// Where the place is that it looked for.
    pub const fn at(&self) -> usize {
        self.before
    }

    /// `from` is never a number: whoever wants one goes on from the last row until it is there.
    pub fn see(&mut self, row: Row<'_>, from: &From, order: Order) {
        let new = (row.name, row.is_folder);
        self.total += 1;
        let is_before = match from {
            From::Start | From::Row(_) => false,
            From::End => true,
            From::Name { name, is_folder } => before(new, (name.as_str(), *is_folder), order).is_lt(),
        };
        self.before += usize::from(is_before);
        let is_past = |end: &Option<(Line, bool)>, past: Ordering| {
            end.as_ref().is_some_and(|(name, is_folder)| before(new, (name.as_str(), *is_folder), order) == past)
        };
        if is_past(&self.low, Ordering::Less) || is_past(&self.high, Ordering::Greater) {
            return;
        }
        while !self.rows.has_room(row.name) {
            // The longer side gives way.
            let is_low = self.before_here > self.rows.count - self.before_here;
            let last = if is_low { 0 } else { self.rows.count - 1 };
            let Some(old) = self.rows.get(last) else { return };
            let is_further = before(new, (old.name, old.is_folder), order).is_lt() == is_low;
            let gone = if is_further { row } else { old };
            let gone = Some((Line::of(gone.name), gone.is_folder));
            *(if is_low { &mut self.low } else { &mut self.high }) = gone;
            if is_further {
                return;
            }
            self.rows.remove(last);
            self.before_here -= usize::from(is_low);
        }
        let is_after = |at: &usize| {
            self.rows.get(*at).is_some_and(|other| before(new, (other.name, other.is_folder), order).is_lt())
        };
        let at = (0..self.rows.count).find(is_after).unwrap_or(self.rows.count);
        self.rows.insert(at, row);
        self.before_here += usize::from(is_before);
    }
}

#[cfg(test)]
mod tests {
    use std::{borrow::ToOwned as _, format, vec::Vec};

    use super::*;

    /// The names are of any length, and come in any order.
    #[test]
    fn a_window_has_the_rows_around_its_place_and_no_gap() {
        let name = |at: usize| format!("{at:04}{}", "x".repeat(at * 7 % 90));
        let all: Vec<_> = (0..300).map(|at| at * 67 % 300).collect();
        let around = |from: From| {
            let mut window = Window::default();
            for at in &all {
                window.see(Row { name: &name(*at), is_folder: false, id: 0 }, &from, Order::ByName);
            }
            assert_eq!(window.total, 300);
            let names: Vec<_> =
                (0..window.rows.count()).filter_map(|at| window.rows.get(at)).map(|row| row.name.to_owned()).collect();
            let expected: Vec<_> = (window.first()..).take(names.len()).map(name).collect();
            assert_eq!(names, expected);
            assert!(names.len() > 20, "{}", names.len());
            (window.first(), window.at(), names.len())
        };
        assert_eq!(around(From::Start).0, 0);
        let (first, _, count) = around(From::End);
        assert_eq!(first + count, 300);
        let (first, at, count) = around(From::Name { name: Line::of("0150"), is_folder: false });
        assert!(at == 150 && first + 8 < at && at + 8 < first + count, "{first} {at} {count}");
    }
}
