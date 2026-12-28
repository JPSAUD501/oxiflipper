// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Detail, List, Name, Row, View};
use oxiflipper_ui::{Both, Language, Shown, words::common};

use crate::Tag;

const READ_AGAIN: Both = Both("Read again", "Ler de novo");
const RENAME: Both = Both("Rename", "Renomear");
const FAVORITE: Both = Both("Favorite", "Favorito");
const MOVE_TO: Both = Both("Move to", "Mover para");
const DELETE: Both = Both("Delete", "Apagar");

/// Which menu of a thing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    /// Of one that was read and is not saved.
    Found,
    /// Of one that is a file.
    Saved,
    /// Of a file that is no tag, such as a recording of one. It has no details of its own.
    File,
}

/// A row that only one area has.
#[derive(Clone, Copy, Debug)]
pub struct Extra<D> {
    pub words: Both,
    /// At the end of the row, the same in every language. Empty for none.
    pub note: &'static str,
    /// OK on it sends at once.
    pub sends: bool,
    pub does: D,
}

/// What a row of a menu leads to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chosen<D> {
    /// One of the rows of the area.
    Area(D),
    Details,
    ReadAgain,
    Rename,
    Favorite,
    Place,
    Delete,
}

/// The rows of a menu. The area's own come first, and what takes it away is the last.
pub struct Menus<D: 'static> {
    menu: Menu,
    extra: &'static [Extra<D>],
    last: Option<Extra<D>>,
}

impl<D: Copy> Menus<D> {
    pub fn of<T: Tag<Does = D>>(tag: &T, menu: Menu) -> Self {
        Self { last: tag.last_row(menu), ..Self::new(menu, tag.rows(menu)) }
    }

    /// For a thing that is no tag, such as a recording of one.
    pub const fn new(menu: Menu, extra: &'static [Extra<D>]) -> Self {
        Self { menu, extra, last: None }
    }

    fn shared(&self, row: usize) -> Option<(Both, Chosen<D>)> {
        let row = row.checked_sub(self.extra.len())?;
        Some(match (self.menu, row) {
            (Menu::Found, 0) => (common::DETAILS, Chosen::Details),
            (Menu::Found, 1) => (READ_AGAIN, Chosen::ReadAgain),
            (Menu::Saved | Menu::File, 0) => (RENAME, Chosen::Rename),
            (Menu::Saved | Menu::File, 1) => (FAVORITE, Chosen::Favorite),
            (Menu::Saved | Menu::File, 2) => (MOVE_TO, Chosen::Place),
            (Menu::File, 3) => (common::DETAILS, Chosen::Details),
            (Menu::Saved, 3) | (Menu::File, 4) => (DELETE, Chosen::Delete),
            _ => return None,
        })
    }

    pub const fn count(&self) -> usize {
        self.extra.len()
            + match self.menu {
                Menu::Found => 2,
                Menu::Saved => 4,
                Menu::File => 5,
            }
            + self.last.is_some() as usize
    }

    /// The one of the area that is there.
    fn extra(&self, row: usize) -> Option<&Extra<D>> {
        self.extra.get(row).or(self.last.as_ref().filter(|_| row + 1 == self.count()))
    }

    pub fn at(&self, row: usize) -> Option<Chosen<D>> {
        match self.extra(row) {
            Some(extra) => Some(Chosen::Area(extra.does)),
            None => self.shared(row).map(|(_, chosen)| chosen),
        }
    }

    pub fn show(
        &self,
        name: &'static str,
        title: &str,
        selected: usize,
        is_favorite: bool,
        to: &mut Shown<'_>,
        language: Language,
    ) {
        let open = Action::press(common::OPEN.of(language));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(extra) = self.extra(at) {
                let note = if extra.note.is_empty() { Detail::None } else { Detail::Text(extra.note.into()) };
                let send = Action::press(common::SEND.of(language)).sends();
                let action = if extra.sends { send } else { open };
                return show(Row::new(extra.words.of(language), action).detail(note));
            }
            match self.shared(at) {
                Some((words, Chosen::Favorite)) => {
                    let change = Action::press(common::CHANGE.of(language));
                    show(Row::new(words.of(language), change).detail(Detail::Switch(is_favorite)));
                }
                Some((words, _)) => show(Row::new(words.of(language), open)),
                None => {}
            }
        };
        let list = List { count: self.count(), selected, row: &row, empty: None };
        to.view(name, &View::new(Name(title), Content::Menu(list)));
    }
}
