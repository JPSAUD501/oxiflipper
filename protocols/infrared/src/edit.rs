// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_files::{Data, Field, Line, Part, Piece};

use crate::{Signal, file};

/// A change to the signals of a file. The first signal is 0.
#[derive(Clone, Copy, Debug)]
pub enum Edit<'a> {
    /// The new signal gets this number, or the last one if there are not as many.
    Insert {
        at: usize,
        name: &'a str,
        signal: Signal<'a>,
    },
    Rename {
        at: usize,
        name: &'a str,
    },
    Delete {
        at: usize,
    },
    /// The signal has the number `to` in the end, or the last one if there are not as many.
    Move {
        from: usize,
        to: usize,
    },
}

/// Makes a change. The old file is read once with [`scan`](Self::scan), and then [`pieces`](Self::pieces) says how to
/// make the new one.
#[derive(Clone, Debug)]
pub struct Editor<'a> {
    edit: Edit<'a>,
    count: usize,
    /// The signal that changes, from the `#` before its name to its last field.
    signal: Option<Range<u32>>,
    name: Range<u32>,
    /// Where the new signal goes, when it is not at the end.
    place: Option<u32>,
    /// Where the last line starts, if it has only a `#`. Upstream puts one before each signal.
    mark: Option<u32>,
    end: u32,
    is_open: bool,
}

/// The new file is made of a few of these.
#[derive(Clone, Copy)]
enum Step<'a> {
    /// What the old file has between two offsets.
    Old(u32, u32),
    /// The end that the last line of the old file does not have, when something comes after it.
    Close(bool),
    Name(&'a str),
    Signal(&'a str, Signal<'a>),
}

impl<'a> Editor<'a> {
    pub fn new(edit: Edit<'a>) -> Self {
        Self { edit, count: 0, signal: None, name: 0..0, place: None, mark: None, end: 0, is_open: false }
    }

    pub fn scan(&mut self, part: &Part<'_>) {
        self.end = part.end();
        self.is_open = !part.raw.ends_with(b"\n");
        let mark = self.mark.take();
        let Some(Field { key, .. }) = part.field else {
            let is_mark = part.is_first && part.is_last && part.raw.trim_ascii() == b"#";
            self.mark = is_mark.then_some(part.place.offset);
            return;
        };

        let (changed, place) = match self.edit {
            Edit::Insert { at, .. } => (None, Some(at)),
            Edit::Rename { at, .. } | Edit::Delete { at } => (Some(at), None),
            // It leaves its own place first.
            Edit::Move { from, to } => (Some(from), Some(if to > from { to.saturating_add(1) } else { to })),
        };
        if file::name(part).is_some() {
            let start = mark.unwrap_or(part.place.offset);
            if changed == Some(self.count) {
                self.signal = Some(start..self.end);
                self.name = part.place.offset..self.end;
            }
            if place == Some(self.count) {
                self.place = Some(start);
            }
            self.count += 1;
        } else if changed.is_some_and(|changed| changed + 1 == self.count) {
            self.signal = self.signal.take().map(|signal| signal.start..self.end);
            if key == "name" {
                self.name.end = self.end;
            }
        }
    }

    /// How many signals the old file has.
    pub const fn count(&self) -> usize {
        self.count
    }

    /// None when the file does not have the signal that was to change.
    pub fn pieces(&self) -> Option<impl Iterator<Item = Piece<'a>>> {
        let (end, place) = (self.end, self.place.unwrap_or(self.end));
        let close = |is_needed: bool| Step::Close(is_needed && self.is_open);
        let nothing = Step::Close(false);
        let steps = match (self.edit, self.signal.clone()) {
            (Edit::Insert { name, signal, .. }, _) => {
                [Step::Old(0, place), close(place == end), Step::Signal(name, signal), Step::Old(place, end), nothing]
            }
            (Edit::Rename { name, .. }, Some(_)) => {
                [Step::Old(0, self.name.start), Step::Name(name), Step::Old(self.name.end, end), nothing, nothing]
            }
            (Edit::Delete { .. }, Some(signal)) => {
                [Step::Old(0, signal.start), Step::Old(signal.end, end), nothing, nothing, nothing]
            }
            (Edit::Move { .. }, Some(signal)) if place <= signal.start => [
                Step::Old(0, place),
                Step::Old(signal.start, signal.end),
                close(signal.end == end),
                Step::Old(place, signal.start),
                Step::Old(signal.end, end),
            ],
            (Edit::Move { .. }, Some(signal)) => [
                Step::Old(0, signal.start),
                Step::Old(signal.end, place),
                close(place == end && signal.end < end),
                Step::Old(signal.start, signal.end),
                Step::Old(place, end),
            ],
            (_, None) => return None,
        };
        Some(steps.into_iter().flat_map(Step::pieces))
    }
}

impl<'a> Step<'a> {
    fn pieces(self) -> impl Iterator<Item = Piece<'a>> {
        let one = |piece| [piece, None, None, None, None, None];
        let pieces = match self {
            Self::Old(from, to) => one((from < to).then_some(Piece::Old(from..to))),
            Self::Close(is_needed) => one(is_needed.then_some(Piece::New(Line::Empty))),
            Self::Name(name) => one(Some(Piece::New(Line::Field("name", Data::Text(name))))),
            Self::Signal(name, signal) => signal.lines(name).map(|line| Some(Piece::New(line))),
        };
        pieces.into_iter().flatten()
    }
}
