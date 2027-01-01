// SPDX-License-Identifier: GPL-3.0-only

//! The memory that the screens of an area have together. Each of them has the whole of it while it is on, and reads its own
//! again when it is back.

use oxiflipper_animations::Picture;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::first_menu;
use oxiflipper_ui::{Change, Ending, Stays, Target};

use crate::{
    mine::{fresh::Read, record::Record},
    rows::{Entry, Rows, Window},
    work::{Look, Part, Seen, is_shown},
};

/// It becomes the one that a work needs when that work begins. Then no other work is on that would still put something in.
#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "it is the one place for all of them, and there is no heap")]
pub enum Shared {
    /// Those of a tab, of the menu, or of a list that is put together.
    Rows(Window),
    /// The next one of the animation, while the dolphin moves.
    Next(Picture),
    /// What was read of it so far.
    Record(Record),
    /// What is new since an update.
    Fresh(Read),
}

/// A long list, as far as it is known, and the memory for its rows.
#[derive(Stays)]
pub struct Memory {
    pub rows: Rows,
    pub shared: Shared,
}

impl Default for Memory {
    fn default() -> Self {
        Self::of(Shared::Rows(Window::new()))
    }
}

impl Memory {
    /// For something else than rows, of which nothing is known any more.
    pub fn of(shared: Shared) -> Self {
        Self { rows: Rows::default(), shared }
    }

    pub const fn window(&self) -> Option<&Window> {
        match &self.shared {
            Shared::Rows(rows) => Some(rows),
            _ => None,
        }
    }

    pub const fn window_mut(&mut self) -> Option<&mut Window> {
        match &mut self.shared {
            Shared::Rows(rows) => Some(rows),
            _ => None,
        }
    }

    /// An animation that plays goes on with its next picture.
    pub fn forget_rows(&mut self) {
        self.rows = Rows::default();
        if let Some(window) = self.window_mut() {
            window.clear();
        }
    }

    /// Says whether another thing is there than before. `near` is the row where the person is.
    pub fn put(&mut self, index: usize, target: &Target, is_there: bool, near: usize) -> bool {
        match &mut self.shared {
            Shared::Rows(window) => self.rows.put(window, index, (target, is_there), near),
            _ => false,
        }
    }

    pub fn has_rows(&mut self, count: usize) {
        if let Shared::Rows(window) = &mut self.shared {
            self.rows.is_read(window, count);
        }
    }

    /// The person put one more at the end.
    pub fn add(&mut self, index: usize, target: &Target) {
        if let Shared::Rows(window) = &mut self.shared {
            self.rows.add(window, index, target);
        }
    }

    /// The person carried this row to another place.
    pub fn shift(&mut self, from: usize, to: usize) {
        if let Shared::Rows(window) = &mut self.shared {
            self.rows.shift(window, from, to);
        }
    }

    /// A row that was read from the card.
    pub fn entry(&self, index: usize) -> Option<Entry> {
        self.window()?.get(index)
    }

    /// How many rows the main menu has, as far as anyone knows.
    pub fn count_menu(&self, has: &dyn Fn(&str) -> bool) -> usize {
        self.rows.count.unwrap_or_else(|| menu_as_it_came(has).count())
    }

    /// A row of the main menu.
    pub fn of_menu(&self, index: usize, has: &dyn Fn(&str) -> bool) -> Option<Entry> {
        match self.rows.count {
            None => menu_as_it_came(has).nth(index).map(Entry::ours),
            Some(_) => self.entry(index),
        }
    }

    pub fn begins(&mut self, look: &Look) {
        let (Look::List { from, .. } | Look::Files(Part { from, .. })) = look;
        self.rows.begins(*from);
        if self.window().is_none() {
            self.shared = Shared::Rows(Window::new());
        }
    }

    /// What came of the rows, for who is on the row `selected` and has `near` in the middle of what they see.
    pub fn hears(&mut self, seen: Seen, near: usize, selected: Option<usize>) -> Change {
        let is_other = match seen {
            // What OK acts on is another thing now.
            Seen::Row { index, target, is_there } => {
                self.put(index, &target, is_there, near) && selected == Some(index)
            }
            Seen::Its { index, its } => {
                if let Some(window) = self.window_mut() {
                    window.put_its(index, &its);
                }
                false
            }
            Seen::Count(count) => {
                let had = self.rows.count.replace(count);
                self.has_rows(count);
                had != Some(count)
            }
        };
        if is_other { Change::Moved } else { Change::Stay }
    }

    pub fn is_over(&mut self, ending: Ending) -> Change {
        let had = self.rows.problem;
        self.rows.is_over(match ending {
            Ending::Done => None,
            Ending::Stopped => Some(ProblemCode::Failed),
            Ending::Failed(code) => Some(code),
        });
        if self.rows.problem == had { Change::Stay } else { Change::Moved }
    }
}

/// The rows of the menu while nobody read the list of the person.
fn menu_as_it_came(has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Target> {
    first_menu().filter(|target| is_shown(target, has))
}
