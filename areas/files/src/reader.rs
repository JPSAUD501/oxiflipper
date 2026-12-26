// SPDX-License-Identifier: GPL-3.0-only

//! The part of a file that is at hand while somebody reads it.

use oxiflipper_ui::Stays;
use oxiflipper_design::{Line, Scroll};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::work::Work;

const SIZE: usize = 1536;
/// A page more on each side of what is in sight is enough for any key, and no page has as many bytes.
const BEHIND: usize = 512;
/// What is read begins at one of these, so it is not read again for each line.
const STEP: usize = 256;

#[derive(Stays)]
pub struct Reader {
    bytes: [u8; SIZE],
    /// Where in the file the first of them is.
    base: u32,
    /// All from here to there were read.
    low: u32,
    high: u32,
    pub length: Option<u32>,
    loaded: Option<u32>,
    /// Nobody knows before some of it was read.
    pub is_hex: Option<bool>,
    pub scroll: Scroll,
    /// Nothing more is read until the next key, because the person or a problem stopped it.
    pub halted: Option<ProblemCode>,
}

/// What is at hand as a text, from this byte of the file on.
pub struct Part {
    bytes: [u8; SIZE],
    count: usize,
    pub start: usize,
}

impl Part {
    pub fn text(&self) -> &str {
        str::from_utf8(&self.bytes[..self.count]).unwrap_or_default()
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            bytes: [0; SIZE],
            base: 0,
            low: 0,
            high: 0,
            length: None,
            loaded: None,
            is_hex: None,
            scroll: Scroll::default(),
            halted: None,
        }
    }
}

impl Reader {
    fn wanted(&self) -> u32 {
        let place = self.scroll.place().min(self.length.unwrap_or(0) as usize);
        (place / STEP * STEP).saturating_sub(BEHIND) as u32
    }

    pub fn work(&self, path: &Line) -> Option<Work> {
        let from = self.wanted();
        let is_there = self.loaded == Some(from) || self.halted.is_some();
        (!is_there).then(|| Work::Read { path: path.clone(), from, length: SIZE as u32 })
    }

    /// What was at hand and still is stays in sight until the rest is there.
    pub fn begin(&mut self, from: u32) {
        let (low, high) = (self.low.max(from), self.high.min(from + SIZE as u32));
        if low < high {
            let start = (low - self.base) as usize;
            self.bytes.copy_within(start..start + (high - low) as usize, (low - from) as usize);
            (self.low, self.high) = (low, high);
        } else {
            (self.low, self.high) = (from, from);
        }
        self.base = from;
    }

    pub fn hear(&mut self, at: u32, piece: &[u8]) {
        let Some(start) = at.checked_sub(self.base).map(|start| start as usize) else { return };
        let piece = &piece[..piece.len().min(SIZE.saturating_sub(start))];
        if let Some(place) = self.bytes.get_mut(start..start + piece.len()) {
            place.copy_from_slice(piece);
        }
        let end = at + piece.len() as u32;
        if end >= self.low {
            (self.low, self.high) = (self.base, self.high.max(end));
        }
    }

    pub fn is_over(&mut self) {
        self.loaded = Some(self.base);
        let is_hex = !is_text(self.at_hand());
        self.is_hex.get_or_insert(is_hex);
    }

    fn at_hand(&self) -> &[u8] {
        &self.bytes[(self.low - self.base) as usize..(self.high - self.base) as usize]
    }

    pub fn byte(&self, at: usize) -> Option<u8> {
        self.at_hand().get(at.checked_sub(self.low as usize)?).copied()
    }

    /// Whole lines of it, as far as there are any. What is no letter is a "?", and each byte keeps its place.
    pub fn part(&self) -> Part {
        let all = self.at_hand();
        let place = self.scroll.place().saturating_sub(self.low as usize).min(all.len());
        // A letter can have up to four bytes, and this is not the first one of them.
        let is_inside = |at: &usize| all.get(*at).is_some_and(|byte| byte & 0xc0 == 0x80);
        let start = match all[..place].iter().position(|byte| *byte == b'\n') {
            _ if self.low == 0 => 0,
            Some(at) => at + 1,
            None => (0..4).find(|at| !is_inside(at)).unwrap_or(0).min(all.len()),
        };
        let end = match all[place..].iter().rposition(|byte| *byte == b'\n') {
            _ if self.length.is_none_or(|length| self.high >= length) => all.len(),
            Some(at) => place + at + 1,
            None => (all.len().saturating_sub(4)..all.len()).rev().find(|at| !is_inside(at)).unwrap_or(all.len()),
        };
        let text = &all[start..end.max(start)];
        let mut part = Part { bytes: [0; SIZE], count: text.len(), start: self.low as usize + start };
        let bytes = &mut part.bytes[..text.len()];
        bytes.copy_from_slice(text);
        let mut from = 0;
        while let Err(error) = str::from_utf8(&bytes[from..]) {
            let bad = from + error.valid_up_to();
            let end = bad + error.error_len().unwrap_or(bytes.len() - bad);
            bytes[bad..end].fill(b'?');
            from = end;
        }
        for byte in bytes {
            match *byte {
                b'\t' | b'\r' => *byte = b' ',
                b'\n' => {}
                0..0x20 | 0x7f => *byte = b'?',
                _ => {}
            }
        }
        part
    }
}

/// Good UTF-8 without the signs that no text has. The last letter may not be whole.
fn is_text(bytes: &[u8]) -> bool {
    let is_good = str::from_utf8(bytes).map_or_else(|error| error.error_len().is_none(), |_| true);
    is_good && !bytes.iter().any(|byte| matches!(byte, 0..=8 | 11 | 12 | 14..0x20 | 0x7f))
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::*;

    /// Whoever goes back and forth in a file of any size sees what is in it, also while the rest is still coming.
    #[test]
    fn what_is_at_hand_is_what_the_file_has_there() {
        let file: Vec<u8> =
            (0..20_000_u32).map(|at| if at % 37 == 0 { b'\n' } else { b'a' + (at % 23) as u8 }).collect();
        let mut reader = Reader::default();
        for place in [0, 3000, 3300, 2900, 900, 19_990, 0] {
            reader.scroll = Scroll::at(place);
            while let Some(Work::Read { from, length, .. }) = reader.work(&Line::default()) {
                reader.begin(from);
                reader.length = Some(file.len() as u32);
                for at in (from as usize..file.len().min((from + length) as usize)).step_by(200) {
                    reader.hear(at as u32, &file[at..file.len().min(at + 200)]);
                    let part = reader.part();
                    let text = part.text().as_bytes();
                    assert_eq!(text, &file[part.start..part.start + text.len()], "{place}");
                }
                reader.is_over();
            }
            assert_eq!(reader.byte(place), Some(file[place]));
            let part = reader.part();
            assert!(part.start <= place && place < part.start + part.text().len(), "{place}");
        }
        assert_eq!(reader.is_hex, Some(false));
    }
}
