// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefMut, cmp::Ordering};

use oxiflipper_design::{Line, Text, Touch, is_same_name, leap, within};
use oxiflipper_kit::{Ask, Entry, Trouble, name_of};

/// How many files are known at once, however many the folder has.
const WINDOW: usize = 24;
/// How many bytes their names have, together. The display shows about ten of them, and they all fit with the longest names
/// that there are.
const NAMES: usize = 1536;
/// As long as the name of a file can be for an app.
const LONGEST_NAME: usize = 128;
/// How far from the selected one they have to be known. The display shows no more than that, and Left and Right go less far.
const NEAR: usize = 9;
/// How many bytes the names of all chosen files have, together.
const CHOSEN: usize = 1536;

/// Where the folder is that a person chooses from. It is too large to be there for an app that asks for no file, so its memory
/// is only taken while the question is there.
pub trait Drawer {
    /// It is [`Folder::empty`] the first time. None is that there is no memory for it.
    fn open(&self) -> Option<RefMut<'_, Folder>>;
    /// None is that it is not open.
    fn inside(&self) -> Option<RefMut<'_, Folder>>;
    fn close(&self);
}

/// The files to choose from, one folder at a time. The folders come first, and then the files, each by name.
///
/// The names are read again and again as the person goes on, because a folder may have thousands of them. What is read is
/// put in its place at once, so one time through the folder is enough for each part of it.
pub struct Folder {
    /// The one that nobody leaves upwards. The one of the app is "".
    top: Line,
    /// The one that is open.
    path: Line,
    /// None is for every file.
    ends: [Text<32>; Ask::ENDS],
    count: usize,
    windows: [Window; 2],
    /// Which of them the person sees. The other one is being read.
    shown: usize,
    found: Found,
    /// By its place among all of them.
    selected: usize,
    /// The one that was selected when what is shown was read.
    read_for: usize,
    /// What is to be read next, and what is being read.
    wanted: Option<Seek>,
    going: Option<Seek>,
    /// It opened where the app said, which may not be there any more.
    is_guess: bool,
    pub(super) picks: Picks,
}

#[derive(Clone, Copy)]
pub(super) enum Found {
    Nothing,
    Files,
    Trouble(Trouble),
}

#[derive(Clone)]
struct Seek {
    to: To,
    /// The person sees this folder, and stays where they are in it.
    is_part: bool,
}

#[derive(Clone)]
enum To {
    First,
    Last,
    Around { name: Text<LONGEST_NAME>, is_folder: bool },
}

#[derive(Clone, Copy)]
pub(super) struct Item<'a> {
    pub name: &'a str,
    pub is_folder: bool,
}

/// Those around one that was looked for, without a gap between them.
struct Window {
    /// One name after the other, in their order.
    names: [u8; NAMES],
    /// Where each name ends.
    ends: [u16; WINDOW],
    /// Which of them are folders, from the lowest bit on.
    folders: u32,
    count: usize,
    /// Some did not fit before the first one, and after the last one. Nothing more comes in there.
    is_cut: [bool; 2],
    /// How many of them are before what was looked for.
    before: usize,
    /// How many there are before that, in the whole folder.
    less: usize,
    total: usize,
    /// How many there are that an app cannot open, because their names are too long.
    too_long: usize,
}

/// Several files, in the order in which they were chosen, one after the other.
pub(super) struct Picks {
    /// 0 is that one file is the answer.
    pub most: usize,
    bytes: [u8; CHOSEN],
    ends: [usize; Ask::FILES],
    pub count: usize,
    /// The row that hands them over is selected.
    pub is_on_first: bool,
}

/// What a touch in the list was for.
pub(super) enum Chose {
    Nothing,
    Moved,
    /// Another folder is open.
    Opened,
    Returned,
    /// There is nothing over the first one.
    Left,
    File,
    HandOver,
}

impl Folder {
    /// What is large in it is a constant of its own, of nothing but zeros: that is filled in where it stays. As one constant
    /// it would be 8 KB of the flash, and put together from small things 14 KB of the stack.
    pub const fn empty() -> Self {
        Self {
            top: const { Line::EMPTY },
            path: const { Line::EMPTY },
            ends: const { [Text::EMPTY; _] },
            count: 0,
            windows: const { [Window::EMPTY; _] },
            shown: 0,
            found: Found::Nothing,
            selected: 0,
            read_for: 0,
            wanted: None,
            going: None,
            is_guess: false,
            picks: const { Picks { most: 0, bytes: [0; _], ends: [0; _], count: 0, is_on_first: false } },
        }
    }

    /// `at` is a file in it, or in a folder under it. `most` is 0 for one file.
    pub(super) fn open(&mut self, top: &str, ends: &[&str], at: Option<&str>, most: usize) {
        let top = top.trim_end_matches('/');
        (self.top, self.count) = (Line::of(top), ends.len().min(Ask::ENDS));
        for (place, end) in self.ends.iter_mut().zip(ends) {
            *place = Text::of(end);
        }
        (self.picks.most, self.picks.count, self.picks.is_on_first) = (most, 0, false);
        let under = at.filter(|at| {
            let rest =
                at.split_at_checked(top.len()).filter(|(start, _)| is_same_name(start, top)).map(|(_, rest)| rest);
            rest.is_some_and(|rest| rest.starts_with('/') != top.is_empty())
        });
        self.is_guess = under.is_some();
        match under.map(|at| at.rsplit_once('/').unwrap_or(("", at))) {
            Some((path, name)) => {
                self.path = Line::of(path);
                self.go(To::Around { name: Text::of(name), is_folder: false });
            }
            None => {
                self.path = self.top.clone();
                self.go(To::First);
            }
        }
    }

    fn go(&mut self, to: To) {
        (self.found, self.selected) = (Found::Nothing, 0);
        self.windows[self.shown].clear();
        self.wanted = Some(Seek { to, is_part: false });
    }

    pub(crate) fn wants_more(&self) -> bool {
        self.wanted.is_some()
    }

    /// Which folder to read now. Each entry of it goes to [`Folder::take`], and then the end to [`Folder::finish`].
    pub(crate) fn begin(&mut self) -> Line {
        self.going = self.wanted.take();
        self.windows[1 - self.shown].clear();
        self.path.clone()
    }

    /// It says whether to go on.
    pub(crate) fn take(&mut self, entry: Entry<'_>) -> bool {
        // The person went somewhere else meanwhile.
        if self.wanted.is_some() {
            return false;
        }
        let ends = &self.ends[..self.count];
        let is_asked_for = ends.is_empty() || ends.iter().any(|end| name_of(entry.name, end.as_str()) != entry.name);
        // What comes with the firmware is not what the person looks for.
        let is_ours = entry.is_folder && !ends.is_empty() && is_same_name(entry.name, "assets");
        // A computer hides those with a dot, too.
        if !entry.name.starts_with('.') && !is_ours && (entry.is_folder || is_asked_for) {
            let window = &mut self.windows[1 - self.shown];
            let is_short = self.path.as_str().len() + 1 + entry.name.len() <= size_of_line();
            if !is_short || entry.name.len() > LONGEST_NAME {
                window.too_long += 1;
            } else if let Some(Seek { to, .. }) = &self.going {
                window.put(Item { name: entry.name, is_folder: entry.is_folder }, to);
            }
        }
        true
    }

    /// Whether the picture is another one now.
    pub(crate) fn finish(&mut self, end: Result<(), Trouble>) -> bool {
        let Some(Seek { to, is_part }) = self.going.take().filter(|_| self.wanted.is_none()) else { return false };
        let is_top = is_same_name(self.path.as_str(), self.top.as_str());
        match end {
            Err(_) if core::mem::take(&mut self.is_guess) && !is_top => {
                self.path = self.top.clone();
                self.go(To::First);
                return false;
            }
            // Nobody made it yet.
            Err(Trouble::Gone) if is_top => {}
            Err(trouble) => {
                self.found = Found::Trouble(trouble);
                return true;
            }
            Ok(()) => {}
        }
        self.is_guess = false;
        self.found = Found::Files;
        self.shown = 1 - self.shown;
        let window = &self.windows[self.shown];
        let place = match to {
            To::First => 0,
            To::Last => window.rows(),
            To::Around { .. } => window.less,
        };
        self.read_for = within(place, window.rows());
        self.selected = if is_part { within(self.selected, window.rows()) } else { self.read_for };
        self.look_ahead();
        true
    }

    fn window(&self) -> &Window {
        &self.windows[self.shown]
    }

    pub(super) const fn found(&self) -> Found {
        self.found
    }

    pub(super) fn too_long(&self) -> usize {
        self.window().too_long
    }

    /// The names of files without this at their end, when there is only one that they can have.
    pub(super) fn end(&self) -> &str {
        if self.count == 1 { self.ends[0].as_str() } else { "" }
    }

    /// The folder that is open, when it is not the first one.
    pub(super) fn inner(&self) -> Option<&str> {
        let is_top = is_same_name(self.path.as_str(), self.top.as_str());
        (!is_top).then(|| name_of(self.path.as_str(), ""))
    }

    /// Those before the first file: the one that hands over what was chosen, as soon as there is anything to choose.
    pub(super) fn first_rows(&self) -> usize {
        usize::from(self.picks.most > 0 && (self.window().rows() > 0 || self.picks.count > 0))
    }

    pub(super) fn rows(&self) -> usize {
        self.first_rows() + self.window().rows()
    }

    /// The one that is selected.
    pub(super) fn row(&self) -> usize {
        if self.is_on_first() { 0 } else { within(self.first_rows() + self.selected, self.rows()) }
    }

    fn is_on_first(&self) -> bool {
        self.picks.is_on_first && self.first_rows() > 0
    }

    /// None is that it was not read yet, or that it is the last row, which counts those with long names.
    pub(super) fn item(&self, at: usize) -> Option<Item<'_>> {
        let window = self.window();
        window.get(at.checked_sub(window.first())?)
    }

    /// As the app takes it.
    pub(super) fn path_of(&self, name: &str) -> Line {
        let between = if self.path.as_str().is_empty() { "" } else { "/" };
        Line::from_format(format_args!("{}{between}{name}", self.path.as_str()))
    }

    /// The file that is selected, as the app takes it.
    pub(crate) fn chosen(&self) -> Option<Line> {
        self.item(self.selected).map(|item| self.path_of(item.name))
    }

    /// One of several, and how many come after it.
    pub(crate) fn pick(&self, at: usize) -> Option<(Line, u16)> {
        let left = self.picks.count.checked_sub(at + 1)?;
        Some((Line::of(self.picks.get(at)?), u16::try_from(left).unwrap_or(u16::MAX)))
    }

    pub(super) fn touch(&mut self, touch: Touch, is_ok: bool, is_back: bool) -> Chose {
        if is_back {
            let Some(name) = self.inner().map(Text::of) else { return Chose::Left };
            let path = self.path.as_str().rsplit_once('/').map_or("", |(path, _)| path);
            self.path = Line::of(path);
            self.picks.is_on_first = false;
            self.go(To::Around { name, is_folder: true });
            return Chose::Returned;
        }
        if is_ok && self.is_on_first() {
            return Chose::HandOver;
        }
        if is_ok {
            let Some(item) = self.item(self.selected) else { return Chose::Nothing };
            let path = self.path_of(item.name);
            if item.is_folder {
                self.path = path;
                self.go(To::First);
                return Chose::Opened;
            }
            if self.picks.most == 0 {
                return Chose::File;
            }
            self.picks.turn(path.as_str());
            return Chose::Moved;
        }
        let (before, first) = (self.row(), self.first_rows());
        let next = leap(before, self.rows(), touch);
        self.picks.is_on_first = next < first;
        self.selected = next.saturating_sub(first);
        self.look_ahead();
        if next == before { Chose::Nothing } else { Chose::Moved }
    }

    /// Has the names around the selected one read before anybody sees that they are missing.
    fn look_ahead(&mut self) {
        let window = self.window();
        let known = window.first()..window.first() + window.count;
        let (from, to) = (self.selected.saturating_sub(NEAR), (self.selected + NEAR + 1).min(window.total));
        // With long names there may be fewer than that around it, and to read them once more would bring no others.
        let is_known = from >= known.start && to <= known.end || self.selected == self.read_for;
        if is_known || window.total == 0 {
            return;
        }
        let to = match self.item(self.selected) {
            Some(Item { name, is_folder }) => To::Around { name: Text::of(name), is_folder },
            // Up on the first row goes round to the end, and back.
            None if self.selected == 0 => To::First,
            None => To::Last,
        };
        self.wanted = Some(Seek { to, is_part: true });
    }
}

const fn size_of_line() -> usize {
    4 * oxiflipper_design::LONGEST
}

impl Window {
    const EMPTY: Self = Self {
        names: [0; _],
        ends: [0; _],
        folders: 0,
        count: 0,
        is_cut: [false; 2],
        before: 0,
        less: 0,
        total: 0,
        too_long: 0,
    };

    fn clear(&mut self) {
        (self.count, self.before, self.less, self.total, self.too_long) = (0, 0, 0, 0, 0);
        (self.folders, self.is_cut) = (0, [false; 2]);
    }

    /// With the one that counts what is not there.
    fn rows(&self) -> usize {
        self.total + usize::from(self.too_long > 0)
    }

    /// The place of the first one that is known, among all of them.
    fn first(&self) -> usize {
        self.less - self.before
    }

    /// Where the name at this place starts, and for the one after the last where there is room.
    fn start(&self, at: usize) -> usize {
        at.checked_sub(1).map_or(0, |before| usize::from(self.ends[before]))
    }

    fn get(&self, at: usize) -> Option<Item<'_>> {
        let end = *self.ends[..self.count].get(at)?;
        let name = self.names.get(self.start(at)..end.into())?;
        Some(Item { name: str::from_utf8(name).ok()?, is_folder: self.folders >> at & 1 == 1 })
    }

    /// Keeps those that are closest to what is looked for.
    fn put(&mut self, item: Item<'_>, to: &To) {
        self.total += 1;
        let (is_before, most_before) = match to {
            To::First => (false, 0),
            To::Last => (true, WINDOW),
            To::Around { name, is_folder } => {
                (item.order(Item { name: name.as_str(), is_folder: *is_folder }).is_lt(), WINDOW / 2)
            }
        };
        self.less += usize::from(is_before);
        let mut at =
            (0..self.count).take_while(|at| self.get(*at).is_some_and(|other| other.order(item).is_lt())).count();
        loop {
            if at == 0 && self.is_cut[0] || at == self.count && self.is_cut[1] {
                return;
            }
            let before = self.before + usize::from(is_before);
            let after = self.count + 1 - before;
            let is_full = self.start(self.count) + item.name.len() > NAMES;
            // One that is the farthest itself does not come in.
            if before > most_before || is_full && before >= after {
                self.is_cut[0] = true;
                if at > 0 {
                    self.leave_out(0);
                    (self.before, at) = (self.before - 1, at - 1);
                }
            } else if after > WINDOW - most_before || is_full {
                self.is_cut[1] = true;
                if at < self.count {
                    self.leave_out(self.count - 1);
                }
            } else {
                break;
            }
        }
        let (start, end, length) = (self.start(at), self.start(self.count), item.name.len());
        self.names.copy_within(start..end, start + length);
        self.names[start..start + length].copy_from_slice(item.name.as_bytes());
        self.ends[at..=self.count].rotate_right(1);
        self.ends[at] = start as u16;
        self.count += 1;
        self.before += usize::from(is_before);
        self.ends[at..self.count].iter_mut().for_each(|end| *end += length as u16);
        let under = (1 << at) - 1;
        self.folders = self.folders & under | u32::from(item.is_folder) << at | (self.folders & !under) << 1;
    }

    /// The first one or the last one.
    fn leave_out(&mut self, at: usize) {
        self.count -= 1;
        if at == 0 {
            let length = self.ends[0];
            self.names.copy_within(usize::from(length).., 0);
            self.ends.rotate_left(1);
            self.ends[..self.count].iter_mut().for_each(|end| *end -= length);
            self.folders >>= 1;
        } else {
            self.folders &= (1 << at) - 1;
        }
    }
}

impl Item<'_> {
    fn order(self, other: Item<'_>) -> Ordering {
        // The folders first.
        other.is_folder.cmp(&self.is_folder).then_with(|| {
            let (one, two) = (self.name.chars(), other.name.chars());
            one.flat_map(char::to_lowercase).cmp(two.flat_map(char::to_lowercase))
        })
    }
}

impl Picks {
    fn get(&self, at: usize) -> Option<&str> {
        let end = *self.ends[..self.count].get(at)?;
        let start = at.checked_sub(1).map_or(0, |before| self.ends[before]);
        str::from_utf8(self.bytes.get(start..end)?).ok()
    }

    pub(super) fn place(&self, file: &str) -> Option<usize> {
        (0..self.count).find(|at| self.get(*at) == Some(file))
    }

    /// Whether one more can be chosen, with a path as long as this one.
    pub(super) fn has_room(&self, file: &str) -> bool {
        self.count < self.most && self.length() + file.len() <= CHOSEN
    }

    fn length(&self) -> usize {
        self.count.checked_sub(1).map_or(0, |last| self.ends[last])
    }

    /// Chooses it, or not any more.
    fn turn(&mut self, file: &str) {
        let length = self.length();
        if let Some(at) = self.place(file) {
            let end = self.ends[at];
            self.bytes.copy_within(end..length, end - file.len());
            self.ends[at..self.count].rotate_left(1);
            self.count -= 1;
            self.ends[at..self.count].iter_mut().for_each(|end| *end -= file.len());
        } else if self.has_room(file) {
            let end = length + file.len();
            self.bytes[length..end].copy_from_slice(file.as_bytes());
            self.ends[self.count] = end;
            self.count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::vec::Vec;

    use proptest::prelude::*;

    use super::*;

    proptest! {
        /// Whatever the order of the card, and however long the names are.
        #[test]
        fn what_is_known_of_a_folder_has_no_gap(
            names in prop::collection::hash_set(("[a-dé]{1,60}", any::<bool>()), 1..90),
            at in any::<prop::sample::Index>(),
            way in 0..3,
        ) {
            let entries: Vec<Item<'_>> = names.iter().map(|(name, is_folder)| Item { name, is_folder: *is_folder }).collect();
            let mut sorted = entries.clone();
            sorted.sort_by(|one, other| one.order(*other));
            let place = at.index(sorted.len());
            let (to, less) = match way {
                0 => (To::First, 0),
                1 => (To::Last, sorted.len()),
                _ => (To::Around { name: Text::of(sorted[place].name), is_folder: sorted[place].is_folder }, place),
            };
            let mut window = Window::EMPTY;
            entries.iter().for_each(|entry| window.put(*entry, &to));
            prop_assert_eq!((window.total, window.less), (sorted.len(), less));
            let known: Vec<_> = (0..window.count).map(|at| window.get(at).map(|item| (item.name, item.is_folder))).collect();
            let all: Vec<_> = sorted.iter().map(|item| Some((item.name, item.is_folder))).collect();
            prop_assert_eq!(&known[..], &all[window.first()..][..window.count]);
            // Around the one that is looked for, as many as there is room for with the longest names.
            let least = if way == 2 { place.saturating_sub(4)..(place + 5).min(all.len()) } else { less..less };
            prop_assert!(window.first() <= least.start && least.end <= window.first() + window.count);
        }
    }
}
