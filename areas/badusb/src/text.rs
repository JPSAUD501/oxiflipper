// SPDX-License-Identifier: GPL-3.0-only

//! The part of a script that the person is reading. The rest stays on the card.

/// How much of it is in memory.
use oxiflipper_ui::Stays;
pub const SIZE: usize = 1024;

/// When less than this is left around the first line in sight, the next part is read. It is more than a page.
const NEAR: usize = 256;

#[derive(Stays)]
pub struct Part {
    bytes: [u8; SIZE],
    /// Where the memory starts in the file.
    from: usize,
    /// What of the memory is there: from here,
    start: usize,
    /// and up to here.
    end: usize,
    /// How much of what goes before `start` came already.
    ahead: usize,
}

impl Default for Part {
    fn default() -> Self {
        Self { bytes: [0; SIZE], from: 0, start: 0, end: 0, ahead: 0 }
    }
}

impl Part {
    /// Where to read from so that the text around this place is there, in a file of this size.
    pub fn wants(&self, place: usize, size: usize) -> Option<usize> {
        let (first, last) = (self.from + self.start, self.from + self.end);
        let is_near = place < first + NEAR && first > 0 || place + NEAR > last && last < size;
        is_near.then(|| place.saturating_sub(SIZE / 2).min(size.saturating_sub(SIZE)))
    }

    /// The part from this place on is about to come. What of it is there stays, so that the page does not go away.
    pub fn go_to(&mut self, from: usize) {
        let (first, last) = (self.from + self.start, self.from + self.end);
        let (first, last) = (first.clamp(from, from + SIZE), last.clamp(from, from + SIZE));
        if first < last {
            self.bytes.copy_within(first - self.from..last - self.from, first - from);
        }
        (self.from, self.start, self.end, self.ahead) = (from, first - from, last.max(first) - from, 0);
        if self.start == self.end {
            (self.start, self.end) = (0, 0);
        }
    }

    /// It comes in order.
    pub fn put(&mut self, at: usize, bytes: &[u8]) {
        let Some(at) = at.checked_sub(self.from) else { return };
        let Some(room) = self.bytes.get_mut(at..at + bytes.len()) else { return };
        room.copy_from_slice(bytes);
        let end = at + bytes.len();
        if at == self.ahead {
            self.ahead = end;
        }
        if self.ahead >= self.start {
            (self.start, self.end) = (0, self.end.max(end));
        }
        self.mend();
    }

    /// A page is a text, and each byte that is part of no letter counts as one.
    fn mend(&mut self) {
        let mut at = self.start;
        while let Some(rest) = self.bytes.get_mut(at..self.end)
            && let Err(error) = str::from_utf8(rest)
            && let Some(broken) = error.error_len()
        {
            let from = error.valid_up_to();
            rest[from..from + broken].fill(b'?');
            at += from + broken;
        }
    }

    pub fn text(&self) -> &str {
        let there = self.bytes.get(self.start..self.end).unwrap_or_default();
        there.utf8_chunks().next().map_or("", |chunk| chunk.valid())
    }

    /// The line that starts at this place of the file, or as much of it as is there.
    pub fn line(&self, at: usize) -> &str {
        let rest = at.checked_sub(self.before()).and_then(|at| self.text().get(at..));
        rest.and_then(|rest| rest.lines().next()).unwrap_or_default()
    }

    /// Where the text starts in the file.
    pub fn before(&self) -> usize {
        self.from + self.start
    }

    pub fn end(&self) -> usize {
        self.from + self.end
    }
}
