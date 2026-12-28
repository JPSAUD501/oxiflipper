// SPDX-License-Identifier: GPL-3.0-only

//! The large things on the screens. There is one at a time, because an area is small.

use core::fmt::Write as _;
use core::iter;

use oxiflipper_design::{Page, Reading, Scroll, Text, Touch};
use oxiflipper_script::Fault;
use oxiflipper_ui::Stays;

use crate::work::{END, ListRow, ROOM, ROWS, Sort};

/// How many scripts of one folder there is room for, and how many bytes for all their names.
const MOST: usize = 80;
const NAMES: usize = 1700;

/// The scripts of a folder by their names, and then its folders.
#[derive(Stays)]
pub struct Entries {
    names: [u8; NAMES],
    used: usize,
    /// Where each name is, in the order of the list.
    all: [Place; MOST],
    count: usize,
    is_cut: bool,
}

#[derive(Clone, Copy, Stays)]
struct Place {
    start: u16,
    length: u8,
    sort: Sort,
}

impl Entries {
    pub const fn new() -> Self {
        let nowhere = Place { start: 0, length: 0, sort: Sort::Folder };
        Self { names: [0; NAMES], used: 0, all: [nowhere; MOST], count: 0, is_cut: false }
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    /// There is more in the folder than there is room for.
    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    pub fn get(&self, at: usize) -> Option<(&str, Sort)> {
        let Place { start, length, sort } = *self.all[..self.count].get(at)?;
        let name = &self.names[start.into()..][..length.into()];
        Some((str::from_utf8(name).unwrap_or_default(), sort))
    }

    /// Two folders of the same name are one.
    pub fn push(&mut self, name: &str, sort: Sort) {
        let is_folder = sort == Sort::Folder;
        fn small(name: &str) -> impl Iterator<Item = char> {
            name.chars().flat_map(char::to_lowercase)
        }
        let order = |other: (&str, Sort)| {
            is_folder.cmp(&(other.1 == Sort::Folder)).then_with(|| small(name).cmp(small(other.0)))
        };
        let mut at = self.count;
        for (index, other) in (0..self.count).filter_map(|index| Some((index, self.get(index)?))) {
            let order = order(other);
            if order.is_eq() && is_folder {
                return;
            }
            if order.is_lt() {
                at = index;
                break;
            }
        }
        let end = self.used + name.len();
        let length = u8::try_from(name.len()).ok();
        let (Some(room), Some(length)) = (self.names.get_mut(self.used..end).filter(|_| self.count < MOST), length)
        else {
            self.is_cut = true;
            return;
        };
        room.copy_from_slice(name.as_bytes());
        self.all[at..=self.count].rotate_right(1);
        self.all[at] = Place { start: self.used as u16, length, sort };
        (self.used, self.count) = (end, self.count + 1);
    }
}

/// What came of a line of "Try code".
#[derive(Stays)]
pub struct Tried {
    pub window: Window,
    pub lines: Lines,
    /// Why it stopped, and what that is about.
    pub wrong: Option<(Fault, Text<96>)>,
}

/// The last lines that were typed, the newest first, as many as there is room for.
#[derive(Default, Stays)]
pub struct Lines(Text<440>);

impl Lines {
    const MOST: usize = 10;

    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.0.as_str().lines()
    }

    /// One that was there comes to the front.
    pub fn push(&mut self, line: &str) {
        let mut new = Text::default();
        for one in iter::once(line).chain(self.all().filter(|one| *one != line)).take(Self::MOST) {
            let mut with = new.clone();
            if writeln!(with, "{one}").is_err() {
                break;
            }
            new = with;
        }
        self.0 = new;
    }
}

/// The part of a long text that is at hand, with the next one while it comes.
#[derive(Stays)]
pub struct Window {
    now: Part,
    next: Part,
    /// Of all of it.
    whole: usize,
    scroll: Scroll,
    /// It goes on with the end of what comes, for as long as the person does not go up.
    follows: bool,
    /// How much there was when they did.
    seen: usize,
    /// Which part has to be at hand, and for which one the last work was.
    asked: u32,
    got: Option<u32>,
    pub is_there: bool,
}

#[derive(Stays)]
struct Part {
    from: usize,
    used: usize,
    bytes: [u8; ROOM],
}

impl Part {
    const EMPTY: Self = Self { from: 0, used: 0, bytes: [0; ROOM] };

    fn text(&self) -> &str {
        str::from_utf8(&self.bytes[..self.used]).unwrap_or_default()
    }
}

/// More than any key goes on a display: two pages.
const AHEAD: usize = 300;

impl Window {
    pub const fn new() -> Self {
        Self::with(Scroll::at(0), 0)
    }

    /// It begins at its end, and stays there while more comes.
    pub const fn end() -> Self {
        Self { follows: true, ..Self::with(Scroll::end(), END) }
    }

    /// It begins with the line that this byte is in.
    pub const fn at(byte: usize) -> Self {
        Self::with(Scroll::at(byte), byte.saturating_sub(ROOM / 2) as u32)
    }

    const fn with(scroll: Scroll, asked: u32) -> Self {
        let (now, next) = (Part::EMPTY, Part::EMPTY);
        Self { now, next, whole: 0, scroll, follows: false, seen: 0, asked, got: None, is_there: false }
    }

    /// Of a scene.
    pub fn of(text: &str, scroll: Scroll) -> Self {
        let mut window = Self::with(scroll, 0);
        window.push(text);
        window.ends(0, text.len());
        window.is_done();
        window
    }

    /// From which byte on it has to be, while somebody tells what comes.
    pub fn asked(&self) -> u32 {
        // The person just left the end, and what is there stays there.
        if self.asked == END && !self.scroll.is_at_end() { self.now.from as u32 } else { self.asked }
    }

    /// The same for a work that gives one part and is over.
    pub fn wants(&self) -> Option<u32> {
        Some(self.asked).filter(|asked| self.got != Some(*asked))
    }

    /// The last work is over, however it went.
    pub const fn is_done(&mut self) {
        self.got = Some(self.asked);
    }

    pub fn text(&self) -> &str {
        self.now.text()
    }

    /// The place of its first byte in the whole.
    pub const fn from(&self) -> usize {
        self.now.from
    }

    pub const fn is_empty(&self) -> bool {
        self.whole == 0
    }

    /// Something came after the person went up from the end.
    pub fn has_news(&self) -> bool {
        self.follows && !self.scroll.is_at_end() && self.whole > self.seen
    }

    /// The pieces come again from the first one.
    pub const fn begins(&mut self) {
        self.next.used = 0;
    }

    pub fn push(&mut self, piece: &str) {
        let end = self.next.used + piece.len();
        if let Some(room) = self.next.bytes.get_mut(self.next.used..end) {
            room.copy_from_slice(piece.as_bytes());
            self.next.used = end;
        }
    }

    pub fn ends(&mut self, from: usize, whole: usize) {
        core::mem::swap(&mut self.now, &mut self.next);
        self.now.from = from;
        self.next.used = 0;
        (self.whole, self.is_there) = (whole, true);
    }

    /// Moves it, and asks for another part when this one is nearly over.
    pub fn touch(&mut self, touch: Touch) {
        self.scroll.touch(touch);
        if self.scroll.is_at_end() {
            (self.asked, self.seen) = (END, self.whole);
            return;
        }
        let (place, end) = (self.scroll.place(), self.now.from + self.now.used);
        let is_short = place < self.now.from + AHEAD && self.now.from > 0 || place + AHEAD > end && end < self.whole;
        if self.asked == END {
            self.asked = self.now.from as u32;
        }
        if is_short {
            self.asked = place.saturating_sub(ROOM / 2) as u32;
        }
    }

    pub fn page<'a>(&'a self, reading: impl FnOnce(&'a str) -> Reading<'a>) -> Page<'a> {
        let (before, end) = (self.now.from, self.now.from + self.now.used);
        Page { before, after: self.whole.saturating_sub(end), ..Page::of(reading(self.text()), &self.scroll) }
    }
}

/// The rows of a list that a script made, around the one that is selected.
#[derive(Stays)]
pub struct Rows([Option<(u32, ListRow)>; ROWS]);

impl Rows {
    pub const fn new() -> Self {
        Self([const { None }; ROWS])
    }

    pub fn put(&mut self, at: u32, row: ListRow) {
        self.0[at as usize % ROWS] = Some((at, row));
    }

    pub fn get(&self, at: u32) -> Option<&ListRow> {
        self.0[at as usize % ROWS].as_ref().filter(|row| row.0 == at).map(|row| &row.1)
    }

    pub fn get_mut(&mut self, at: u32) -> Option<&mut ListRow> {
        self.0[at as usize % ROWS].as_mut().filter(|row| row.0 == at).map(|row| &mut row.1)
    }

    /// The first row that has to be at hand when this one is selected.
    pub const fn look(selected: usize) -> u32 {
        // In steps, so that a key does not ask for all of them again.
        (selected.saturating_sub(ROWS / 2 - 2) / 4 * 4) as u32
    }
}
