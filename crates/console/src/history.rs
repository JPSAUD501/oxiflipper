// SPDX-License-Identifier: GPL-3.0-only

const ROOM: usize = 1024;
/// How long a line is goes before it.
const LENGTH: usize = 2;

/// The lines that were typed before, the last one first and none of them twice. The oldest go when there is no room.
///
/// While the person looks at older lines, the one that they were typing is the first.
pub(crate) struct History {
    bytes: [u8; ROOM],
    end: usize,
}

impl History {
    pub const fn new() -> Self {
        Self { bytes: [0; ROOM], end: 0 }
    }

    fn after(&self, start: usize) -> usize {
        start + LENGTH + usize::from(u16::from_le_bytes([self.bytes[start], self.bytes[start + 1]]))
    }

    /// Where each line starts and ends.
    fn places(&self) -> impl Iterator<Item = (usize, usize)> {
        let next = move |start: usize| (start < self.end).then(|| (start, self.after(start)));
        core::iter::successors(next(0), move |(_, end)| next(*end))
    }

    pub fn get(&self, number: usize) -> Option<&[u8]> {
        self.places().nth(number).map(|(start, end)| &self.bytes[start + LENGTH..end])
    }

    pub fn add(&mut self, line: &[u8]) {
        let same = self.places().find(|(start, end)| self.bytes[start + LENGTH..*end] == *line);
        if let Some((start, end)) = same {
            self.remove(start, end);
        }
        self.put(line);
    }

    /// Puts a line first, whether it is there already or not. False when it is too long.
    pub fn put(&mut self, line: &[u8]) -> bool {
        let size = LENGTH + line.len();
        if size > ROOM {
            return false;
        }
        while self.end + size > ROOM {
            self.end = self.places().last().map_or(0, |(start, _)| start);
        }
        self.bytes.copy_within(..self.end, size);
        self.bytes[..LENGTH].copy_from_slice(&(line.len() as u16).to_le_bytes());
        self.bytes[LENGTH..size].copy_from_slice(line);
        self.end += size;
        true
    }

    pub fn remove_first(&mut self) {
        if self.end > 0 {
            self.remove(0, self.after(0));
        }
    }

    fn remove(&mut self, start: usize, end: usize) {
        self.bytes.copy_within(end..self.end, start);
        self.end -= end - start;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{string::String, vec::Vec};

    #[test]
    fn the_oldest_lines_make_room() {
        let mut history = History::new();
        let lines = |history: &History| -> Vec<String> {
            (0..).map_while(|number| history.get(number)).map(|line| String::from_utf8_lossy(line).into()).collect()
        };
        let long = "x".repeat(400);
        for line in ["a", &long, "b", "a"] {
            history.add(line.as_bytes());
        }
        assert_eq!(lines(&history), ["a", "b", &long]);
        let longer = "y".repeat(700);
        history.add(longer.as_bytes());
        assert_eq!(lines(&history), [&longer, "a", "b"]);
        let longest = "z".repeat(ROOM - LENGTH);
        history.add(longest.as_bytes());
        assert_eq!(lines(&history), [longest]);
    }
}
