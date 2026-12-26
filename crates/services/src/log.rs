// SPDX-License-Identifier: GPL-3.0-only

//! The last things that happened, for a developer. New lines push the oldest ones out, and whoever reads too slowly is
//! told how many they missed. A line looks as in upstream's log, so the same programs can read it.

use core::fmt;

/// How much gets into the log, from less to more. The numbers are upstream's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Level {
    Error = 2,
    Warning = 3,
    Info = 4,
    Debug = 5,
    Trace = 6,
}

impl Level {
    const fn from_number(number: u8) -> Self {
        match number {
            0..=2 => Self::Error,
            3 => Self::Warning,
            4 => Self::Info,
            5 => Self::Debug,
            _ => Self::Trace,
        }
    }

    pub const fn letter(self) -> char {
        match self {
            Self::Error => 'E',
            Self::Warning => 'W',
            Self::Info => 'I',
            Self::Debug => 'D',
            Self::Trace => 'T',
        }
    }

    /// For a terminal.
    const fn color(self) -> &'static str {
        match self {
            Self::Error => "\x1b[0;31m",
            Self::Warning => "\x1b[0;33m",
            Self::Info => "\x1b[0;32m",
            Self::Debug => "\x1b[0;34m",
            Self::Trace => "\x1b[0;35m",
        }
    }
}

/// How long a line can be, with its tag. More than that is cut off.
pub const LONGEST: usize = 160;
/// Its length, its level, its time, and the length of its tag.
const HEAD: usize = 7;

/// One line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line<'l> {
    pub level: Level,
    /// Milliseconds since the start.
    pub time: u32,
    /// Who says it.
    pub tag: &'l str,
    pub text: &'l str,
}

impl fmt::Display for Line<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { level, time, tag, text } = self;
        write!(f, "{time} {}[{}][{tag}] \x1b[0m{text}\r\n", level.color(), level.letter())
    }
}

/// The lines. Those of the firmware and those of the apps are each in a ring of this many bytes, so an app that says the
/// same for ever pushes out only what apps said. Whoever reads has them in one row, by their time.
pub struct Log<const SIZE: usize> {
    own: Ring<SIZE>,
    apps: Ring<SIZE>,
}

/// Where somebody is in the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reader {
    own: Place,
    apps: Place,
}

struct Ring<const SIZE: usize> {
    ring: [u8; SIZE],
    /// Where the oldest line starts and where the next one goes. They only grow, and go around with the numbers.
    oldest: Place,
    next: Place,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Place {
    offset: u32,
    /// How many lines came before this one.
    number: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Read<'l> {
    Line(Line<'l>),
    /// This many were pushed out before this one could read them.
    Lost(u32),
}

impl<const SIZE: usize> Log<SIZE> {
    pub const fn new() -> Self {
        Self { own: Ring::new(), apps: Ring::new() }
    }

    /// For one that reads from the oldest line on.
    pub const fn reader(&self) -> Reader {
        Reader { own: self.own.oldest, apps: self.apps.oldest }
    }

    pub fn push(&mut self, line: Line<'_>) {
        self.own.push(line);
    }

    /// The same for what an app says.
    pub fn push_of_app(&mut self, line: Line<'_>) {
        self.apps.push(line);
    }

    /// Whether [`read`](Self::read) has something for this reader.
    pub const fn has_more(&self, reader: &Reader) -> bool {
        self.own.has_more(&reader.own) || self.apps.has_more(&reader.apps)
    }

    /// The next line for this reader, or nothing while there is no new one.
    pub fn read<'l>(&self, reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
        let is_app = match (self.own.time(&reader.own), self.apps.time(&reader.apps)) {
            (Some(own), Some(app)) => (app.wrapping_sub(own) as i32) < 0,
            (own, _) => own.is_none(),
        };
        if is_app { self.apps.read(&mut reader.apps, room) } else { self.own.read(&mut reader.own, room) }
    }
}

impl<const SIZE: usize> Ring<SIZE> {
    const fn new() -> Self {
        const { assert!(SIZE.is_power_of_two() && SIZE >= 2 * (HEAD + LONGEST)) };
        let start = Place { offset: 0, number: 0 };
        Self { ring: [0; SIZE], oldest: start, next: start }
    }

    fn push(&mut self, line: Line<'_>) {
        let tag = &line.tag[..line.tag.floor_char_boundary(LONGEST / 4)];
        let text = &line.text[..line.text.floor_char_boundary(LONGEST - tag.len())];
        let length = (tag.len() + text.len()) as u8;
        while self.next.offset.wrapping_sub(self.oldest.offset) as usize + HEAD + usize::from(length) > SIZE {
            self.oldest = self.after(self.oldest);
        }
        let [a, b, c, d] = line.time.to_le_bytes();
        let head = [length, line.level as u8, a, b, c, d, tag.len() as u8];
        let mut at = self.next.offset;
        for part in [&head, tag.as_bytes(), text.as_bytes()] {
            let start = at as usize % SIZE;
            let first = part.len().min(SIZE - start);
            self.ring[start..][..first].copy_from_slice(&part[..first]);
            self.ring[..part.len() - first].copy_from_slice(&part[first..]);
            at = at.wrapping_add(part.len() as u32);
        }
        self.next = Place { offset: at, number: self.next.number.wrapping_add(1) };
    }

    const fn has_more(&self, reader: &Place) -> bool {
        reader.number != self.next.number
    }

    /// How many were pushed out before this one could read them.
    fn lost(&self, reader: &Place) -> u32 {
        // Pushed out, it is behind the oldest one.
        let lost = self.oldest.number.wrapping_sub(reader.number);
        if lost <= self.next.number.wrapping_sub(reader.number) { lost } else { 0 }
    }

    /// When the next line for this one was said.
    fn time(&self, reader: &Place) -> Option<u32> {
        let next = if self.lost(reader) > 0 { &self.oldest } else { reader };
        self.has_more(next).then(|| {
            let mut time = [0; 4];
            self.copy(next.offset.wrapping_add(2), &mut time);
            u32::from_le_bytes(time)
        })
    }

    fn read<'l>(&self, reader: &mut Place, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
        let lost = self.lost(reader);
        if lost > 0 {
            *reader = self.oldest;
            return Some(Read::Lost(lost));
        }
        if reader.number == self.next.number {
            return None;
        }
        let mut head = [0; HEAD];
        self.copy(reader.offset, &mut head);
        let [length, level, a, b, c, d, tag] = head;
        let bytes = &mut room[..usize::from(length)];
        self.copy(reader.offset.wrapping_add(HEAD as u32), bytes);
        let (tag, text) = bytes.split_at(usize::from(tag));
        *reader = self.after(*reader);
        Some(Read::Line(Line {
            level: Level::from_number(level),
            time: u32::from_le_bytes([a, b, c, d]),
            tag: str::from_utf8(tag).unwrap_or_default(),
            text: str::from_utf8(text).unwrap_or_default(),
        }))
    }

    fn after(&self, reader: Place) -> Place {
        let length = HEAD as u32 + u32::from(self.ring[reader.offset as usize % SIZE]);
        Place { offset: reader.offset.wrapping_add(length), number: reader.number.wrapping_add(1) }
    }

    fn copy(&self, from: u32, to: &mut [u8]) {
        let start = from as usize % SIZE;
        let first = to.len().min(SIZE - start);
        let (head, tail) = to.split_at_mut(first);
        head.copy_from_slice(&self.ring[start..][..first]);
        tail.copy_from_slice(&self.ring[..tail.len()]);
    }
}

impl<const SIZE: usize> Default for Log<SIZE> {
    fn default() -> Self {
        Self::new()
    }
}
