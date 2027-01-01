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

/// The lines, in a ring of this many bytes.
pub struct Log<const SIZE: usize> {
    ring: [u8; SIZE],
    /// Where the oldest line starts and where the next one goes. They only grow, and go around with the numbers.
    oldest: Reader,
    next: Reader,
}

/// Where somebody is in the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reader {
    offset: u32,
    /// How many lines came before this one.
    number: u32,
}

impl Reader {
    /// How many lines it is past, which is also the number of the last one that it read, when the first is 1.
    pub const fn number(&self) -> u32 {
        self.number
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Read<'l> {
    Line(Line<'l>),
    /// This many were pushed out before this one could read them.
    Lost(u32),
}

impl<const SIZE: usize> Log<SIZE> {
    pub const fn new() -> Self {
        const { assert!(SIZE.is_power_of_two() && SIZE >= 2 * (HEAD + LONGEST)) };
        let start = Reader { offset: 0, number: 0 };
        Self { ring: [0; SIZE], oldest: start, next: start }
    }

    /// For memory that a restart leaves as it was: the lines from before it go on here. When any bits are there instead,
    /// this is a log without lines. Gives where the next line goes.
    pub fn take_up(&mut self) -> Reader {
        if !self.is_whole() {
            (self.oldest, self.next) = (Reader { offset: 0, number: 0 }, Reader { offset: 0, number: 0 });
        }
        self.next
    }

    fn is_whole(&self) -> bool {
        let used = |from: Reader| self.next.offset.wrapping_sub(from.offset) as usize;
        let mut at = self.oldest;
        while used(at) != 0 {
            let mut head = [0; HEAD];
            self.copy(at.offset, &mut head);
            let (length, tag) = (usize::from(head[0]), usize::from(head[HEAD - 1]));
            if used(at) > SIZE || HEAD + length > used(at) || length > LONGEST || tag > length {
                return false;
            }
            at = self.after(at);
        }
        at == self.next
    }

    /// For one that reads from the oldest line on.
    pub const fn reader(&self) -> Reader {
        self.oldest
    }

    /// For one that reads from here on, or from the oldest line when this one is gone.
    pub const fn reader_from(&self, place: Reader) -> Reader {
        if self.oldest.number.wrapping_sub(place.number) as i32 > 0 { self.oldest } else { place }
    }

    /// For one that knows the line with this number and all before it.
    pub fn reader_after(&self, number: u32) -> Reader {
        let kept = self.next.number.wrapping_sub(self.oldest.number);
        let known = number.wrapping_sub(self.oldest.number);
        // One from before the oldest, or from after the next, which is of another start.
        let known = if known > kept { 0 } else { known };
        (0..known).fold(self.oldest, |reader, _| self.after(reader))
    }

    pub fn push(&mut self, line: Line<'_>) {
        let tag = first(line.tag, LONGEST / 4);
        let text = first(line.text, LONGEST - tag.len());
        let length = (tag.len() + text.len()) as u8;
        while self.next.offset.wrapping_sub(self.oldest.offset) as usize + HEAD + usize::from(length) > SIZE {
            self.oldest = self.after(self.oldest);
        }
        let [a, b, c, d] = line.time.to_le_bytes();
        let head = [length, line.level as u8, a, b, c, d, tag.len() as u8];
        let mut at = self.next.offset;
        for part in [&head, tag, text] {
            let start = at as usize % SIZE;
            let first = part.len().min(SIZE - start);
            self.ring[start..][..first].copy_from_slice(&part[..first]);
            self.ring[..part.len() - first].copy_from_slice(&part[first..]);
            at = at.wrapping_add(part.len() as u32);
        }
        self.next = Reader { offset: at, number: self.next.number.wrapping_add(1) };
    }

    /// Whether [`read`](Self::read) has something for this reader.
    pub const fn has_more(&self, reader: &Reader) -> bool {
        reader.number != self.next.number
    }

    /// The next line for this reader, or nothing while there is no new one.
    pub fn read<'l>(&self, reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
        // Pushed out, it is behind the oldest one.
        let lost = self.oldest.number.wrapping_sub(reader.number);
        if lost != 0 && lost <= self.next.number.wrapping_sub(reader.number) {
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

    fn after(&self, reader: Reader) -> Reader {
        let length = HEAD as u32 + u32::from(self.ring[reader.offset as usize % SIZE]);
        Reader { offset: reader.offset.wrapping_add(length), number: reader.number.wrapping_add(1) }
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

/// What fits of a text in this many bytes.
fn first(text: &str, most: usize) -> &[u8] {
    &text.as_bytes()[..text.floor_char_boundary(most)]
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn lines<const SIZE: usize>(log: &Log<SIZE>) -> usize {
        let (mut reader, mut room) = (log.reader(), [0; LONGEST]);
        core::iter::from_fn(|| log.read(&mut reader, &mut room).map(drop)).take(SIZE).count()
    }

    proptest! {
        /// A restart keeps all lines. Memory that lost its power has any bits, and nobody may trip over them.
        #[test]
        fn what_is_there_after_a_restart_can_be_read(
            texts in prop::collection::vec(".{0,60}", 0..40),
            damage in prop::collection::vec((0..520usize, any::<u8>()), 0..4),
        ) {
            let mut log = Log::<512>::new();
            for text in &texts {
                log.push(Line { level: Level::Info, time: 0, tag: "test", text });
            }
            let (before, next) = (lines(&log), log.next);
            for &(at, bits) in &damage {
                match at.checked_sub(512) {
                    None => log.ring[at] ^= bits,
                    Some(at) => log.next.offset ^= u32::from(bits) << at,
                }
            }
            log.take_up();
            let after = lines(&log);
            let is_right = if damage.is_empty() { after == before && log.next == next } else { after < 512 };
            prop_assert!(is_right);
        }
    }
}
