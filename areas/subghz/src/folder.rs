// SPDX-License-Identifier: GPL-3.0-only

use core::cmp::Ordering;
use oxiflipper_ui::Stays;

/// Where everything goes that is saved without a key, by its name on the card.
pub(crate) const AUTOSAVE: &str = "Autosave";
/// The folders that come with the device, or that it makes.
const OURS: [&str; 2] = [AUTOSAVE, "Tesla"];

/// What is in one folder: the folders first, then the files by their names, and what the person did not save after all of
/// it.
#[derive(Stays)]
pub(crate) struct Folder {
    names: [u8; Folder::BYTES],
    used: usize,
    /// Where each name is, in the order of the list.
    all: [Place; Folder::MOST],
    count: usize,
    /// There is more in it than there is room for.
    is_cut: bool,
    pub is_read: bool,
}

#[derive(Clone, Copy, Stays)]
struct Place {
    start: u16,
    length: u8,
    is_folder: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Entry<'a> {
    pub name: &'a str,
    pub is_folder: bool,
}

impl Default for Folder {
    fn default() -> Self {
        let nowhere = Place { start: 0, length: 0, is_folder: false };
        Self { names: [0; Self::BYTES], used: 0, all: [nowhere; Self::MOST], count: 0, is_cut: false, is_read: false }
    }
}

impl Folder {
    const MOST: usize = 60;
    const BYTES: usize = 656;

    /// With one row that only says that not all of it fits.
    pub const fn rows(&self) -> usize {
        self.count + self.is_cut as usize
    }

    pub fn get(&self, at: usize) -> Option<Entry<'_>> {
        let Place { start, length, is_folder } = *self.all[..self.count].get(at)?;
        let name = self.names.get(usize::from(start)..)?.get(..usize::from(length))?;
        Some(Entry { name: str::from_utf8(name).unwrap_or_default(), is_folder })
    }

    pub fn push(&mut self, name: &str, is_folder: bool) {
        let new = Entry { name, is_folder };
        let at = (0..self.count).find(|at| self.get(*at).is_some_and(|other| before(new, other).is_lt()));
        let end = self.used + name.len();
        let room = self.names.get_mut(self.used..end).filter(|_| self.count < Self::MOST);
        let Some((room, length)) = room.zip(u8::try_from(name.len()).ok()) else {
            self.is_cut = true;
            return;
        };
        room.copy_from_slice(name.as_bytes());
        let at = at.unwrap_or(self.count);
        self.all[at..=self.count].rotate_right(1);
        self.all[at] = Place { start: self.used as u16, length, is_folder };
        (self.used, self.count) = (end, self.count + 1);
    }
}

fn before(one: Entry<'_>, other: Entry<'_>) -> Ordering {
    let is_ours = |entry: Entry<'_>| entry.is_folder && OURS.contains(&entry.name);
    let folders_first = || other.is_folder.cmp(&one.is_folder);
    let by_name = || small_letters(one.name).cmp(small_letters(other.name));
    is_ours(one).cmp(&is_ours(other)).then_with(folders_first).then_with(by_name)
}

fn small_letters(name: &str) -> impl Iterator<Item = char> {
    name.chars().flat_map(char::to_lowercase)
}
