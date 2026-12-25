// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use crate::{Data, Field, Line, Part};

/// A piece of a file that is made again from the one that exists.
///
/// The pieces are written one after the other into a new file, which then takes the place of the old one. What nobody
/// asked to change is copied byte by byte, so a comment, and a field that only the other firmware knows, stay as they
/// were.
#[derive(Clone, Debug)]
pub enum Piece<'a> {
    /// These bytes of the old file.
    Old(Range<u32>),
    New(Line<'a>),
}

/// Changes some fields of a file: a counter after it was sent, or a setting.
///
/// The old file is read once with [`scan`](Self::scan), and then [`pieces`](Self::pieces) says how to make the new one.
/// When a key is there more than once, only the first is changed.
#[derive(Clone, Debug)]
pub struct Update<'a, const COUNT: usize> {
    changes: [(&'a str, Change<'a>); COUNT],
    found: [Option<Range<u32>>; COUNT],
    end: u32,
    is_open: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Change<'a> {
    /// Where the field was, or at the end of a file that does not have it.
    Set(Data<'a>),
    Remove,
}

impl<'a, const COUNT: usize> Update<'a, COUNT> {
    pub fn new(changes: [(&'a str, Change<'a>); COUNT]) -> Self {
        Self { changes, found: [const { None }; COUNT], end: 0, is_open: false }
    }

    pub fn scan(&mut self, part: &Part<'_>) {
        self.end = part.end();
        self.is_open = !part.raw.ends_with(b"\n");
        let Some(Field { key, .. }) = part.field else { return };
        let Some(at) = self.changes.iter().position(|(changed, _)| *changed == key) else { return };
        match &mut self.found[at] {
            None => self.found[at] = Some(part.place.offset..part.end()),
            // The next part of the same line.
            Some(line) if !part.is_first && line.end == part.place.offset => line.end = part.end(),
            Some(_) => {}
        }
    }

    pub fn pieces(&self) -> impl Iterator<Item = Piece<'a>> {
        let mut from = 0;
        let mut at = 0;
        let mut is_open = self.is_open;
        let mut line = None;
        core::iter::from_fn(move || {
            if let Some(line) = line.take() {
                return Some(Piece::New(line));
            }
            // First what the file has, in its order.
            let found = self.found.iter().zip(&self.changes);
            let next = found
                .filter_map(|(range, change)| Some((range.clone().filter(|range| range.start >= from)?, change)))
                .min_by_key(|(range, _)| range.start);
            if let Some((range, (key, change))) = next {
                let old = from..range.start;
                from = range.end;
                line = change.line(key);
                // Without the line that had no end, all that is left are whole ones.
                is_open &= from != self.end;
                return Some(Piece::Old(old));
            }
            if from < self.end {
                let old = from..self.end;
                from = self.end;
                return Some(Piece::Old(old));
            }
            // Then what it does not have yet.
            while let Some((key, change)) = self.changes.get(at) {
                let is_new = self.found[at].is_none();
                let Some(new) = change.line(key).filter(|_| is_new) else {
                    at += 1;
                    continue;
                };
                if core::mem::take(&mut is_open) {
                    return Some(Piece::New(Line::Empty));
                }
                at += 1;
                return Some(Piece::New(new));
            }
            None
        })
    }
}

impl<'a> Change<'a> {
    fn line(&self, key: &'a str) -> Option<Line<'a>> {
        match self {
            Self::Set(data) => Some(Line::Field(key, *data)),
            Self::Remove => None,
        }
    }
}
