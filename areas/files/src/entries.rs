// SPDX-License-Identifier: GPL-3.0-only

use core::cmp::Ordering;

use oxiflipper_ui::settings::Order;

/// How many things of one folder there is room for, and how many bytes for all their names.
const MOST: usize = 100;
const NAMES: usize = 2000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub is_folder: bool,
}

/// What is in a folder, by its name, and with the folders first unless the person wants them among the files.
pub struct Entries {
    names: [u8; NAMES],
    used: usize,
    /// Where each name is, in the order of the list.
    all: [Place; MOST],
    count: usize,
    is_cut: bool,
    order: Order,
}

#[derive(Clone, Copy)]
struct Place {
    start: u16,
    length: u16,
    is_folder: bool,
}

impl Entries {
    pub const fn new(order: Order) -> Self {
        let nowhere = Place { start: 0, length: 0, is_folder: false };
        Self { names: [0; NAMES], used: 0, all: [nowhere; MOST], count: 0, is_cut: false, order }
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    /// There is more in the folder than there is room for.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    pub fn get(&self, at: usize) -> Option<Entry<'_>> {
        let Place { start, length, is_folder } = *self.all[..self.count].get(at)?;
        let name = &self.names[start.into()..][..length.into()];
        Some(Entry { name: str::from_utf8(name).unwrap_or_default(), is_folder })
    }

    pub fn push(&mut self, name: &str, is_folder: bool) {
        let new = Entry { name, is_folder };
        let at = (0..self.count).find(|at| self.get(*at).is_some_and(|other| before(new, other, self.order).is_lt()));
        let end = self.used + name.len();
        let Some(room) = self.names.get_mut(self.used..end).filter(|_| self.count < MOST) else {
            self.is_cut = true;
            return;
        };
        room.copy_from_slice(name.as_bytes());
        let at = at.unwrap_or(self.count);
        self.all[at..=self.count].rotate_right(1);
        self.all[at] = Place { start: self.used as u16, length: name.len() as u16, is_folder };
        (self.used, self.count) = (end, self.count + 1);
    }
}

fn before(one: Entry<'_>, other: Entry<'_>, order: Order) -> Ordering {
    let by_kind = if order == Order::FoldersFirst { other.is_folder.cmp(&one.is_folder) } else { Ordering::Equal };
    by_kind.then_with(|| small_letters(one.name).cmp(small_letters(other.name)))
}

fn small_letters(name: &str) -> impl Iterator<Item = char> {
    name.chars().flat_map(char::to_lowercase)
}
