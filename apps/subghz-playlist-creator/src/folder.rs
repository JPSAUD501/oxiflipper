// SPDX-License-Identifier: GPL-3.0-only

//! All the signals of a folder at once.

use oxiflipper_design::{Line, is_same_name};
use oxiflipper_kit::{Files, Trouble, Walk, name_of, path_in};

use crate::playlist::Playlist;

pub const TOP: &str = "/ext/subghz";
const SIGNAL: &str = ".sub";
/// For the names of the folders in one folder, each with a `/` after it, which no name has. It is about a hundred.
const ROOM: usize = 1500;
/// How many things of a folder are looked at in one piece.
const AT_ONCE: usize = 8;

/// The folders in a folder, by their names, to choose one.
pub struct Folders {
    pub path: Line,
    names: [u8; ROOM],
    length: usize,
    /// There are more of them than there is room for.
    pub is_cut: bool,
}

/// Puts the signals of a folder, and of the folders in it, after what a playlist has. They are in the order of their
/// names, and when not all of them fit, it is the last ones that are left out.
pub struct Gathering {
    walk: Walk,
    /// The first one that it added, by its place in the playlist.
    first: usize,
    /// The first one that had no room. None that comes after it goes in, or the playlist would have a gap.
    last: Option<Line>,
    left_out: u32,
}

/// A computer hides the first kind, and the second one has what comes with the firmware.
fn is_for_a_person(name: &str) -> bool {
    !name.starts_with('.') && !is_same_name(name, "assets")
}

/// Whether one name goes before another, in the way that a person looks for it.
fn is_before(one: &str, other: &str) -> bool {
    one.chars().flat_map(char::to_lowercase).lt(other.chars().flat_map(char::to_lowercase))
}

impl Folders {
    pub fn read(files: &mut dyn Files, path: Line) -> Result<Self, Trouble> {
        let mut new = Self { path, names: [0; ROOM], length: 0, is_cut: false };
        let folder = new.path.clone();
        files.list(folder.as_str(), &mut |entry| {
            if entry.is_folder && is_for_a_person(entry.name) {
                new.add(entry.name);
            }
            true
        })?;
        Ok(new)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        str::from_utf8(&self.names[..self.length]).unwrap_or_default().split_terminator('/')
    }

    fn add(&mut self, name: &str) {
        let place = self.iter().take_while(|other| is_before(other, name)).map(|other| other.len() + 1).sum::<usize>();
        let (count, end) = (name.len() + 1, self.length);
        if end + count > ROOM {
            self.is_cut = true;
            return;
        }
        self.names.copy_within(place..end, place + count);
        self.names[place..place + name.len()].copy_from_slice(name.as_bytes());
        self.names[place + name.len()] = b'/';
        self.length = end + count;
    }

    /// The folder that this one is in. None is that it is the first one.
    pub fn above(&self) -> Option<Line> {
        let (above, _) = self.path.as_str().rsplit_once('/')?;
        if self.path.as_str() == TOP { None } else { Line::whole(above) }
    }
}

impl Gathering {
    pub fn new(folder: &Line, list: &Playlist) -> Result<Self, Trouble> {
        Ok(Self { walk: Walk::new(folder.as_str())?, first: list.count(), last: None, left_out: 0 })
    }

    /// Adds some more, and says whether there may be others.
    pub fn step(&mut self, files: &mut dyn Files, list: &mut Playlist) -> Result<bool, Trouble> {
        let Self { walk, first, last, left_out } = self;
        let stepped = walk.step(files, AT_ONCE, &mut |folder, entry| {
            let is_signal = !entry.is_folder && name_of(entry.name, SIGNAL) != entry.name;
            if is_signal && is_for_a_person(entry.name) {
                *left_out += match path_in(folder, entry.name) {
                    Ok(path) => add_in_order(list, *first, last, path),
                    Err(_) => 1,
                };
            }
            entry.is_folder && is_for_a_person(entry.name)
        });
        match stepped {
            // The name of a folder is too long for all that is in it, and the walk goes on after it.
            Err(Trouble::BadName) => {
                *left_out += 1;
                Ok(true)
            }
            stepped => stepped,
        }
    }

    pub fn added(&self, list: &Playlist) -> usize {
        list.count() - self.first
    }

    pub const fn left_out(&self) -> u32 {
        self.left_out
    }

    /// The playlist is as it was before.
    pub fn undo(&self, list: &mut Playlist) {
        while list.count() > self.first {
            list.remove(list.count() - 1);
        }
    }
}

/// Puts a signal in its place among those from `first` on, and says how many were left out for it.
fn add_in_order(list: &mut Playlist, first: usize, last: &mut Option<Line>, path: Line) -> u32 {
    if last.as_ref().is_some_and(|last| !is_before(path.as_str(), last.as_str())) {
        return 1;
    }
    let at = list.place(first, |other| is_before(path.as_str(), other));
    let mut left_out = 0;
    while !list.insert(at, path.as_str()) {
        left_out += 1;
        if list.count() == at {
            *last = Some(path);
            break;
        }
        let end = list.count() - 1;
        *last = list.signal(end).map(|name| Line::from_format(format_args!("{name}")));
        list.remove(end);
    }
    left_out
}
