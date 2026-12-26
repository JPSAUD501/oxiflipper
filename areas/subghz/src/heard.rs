// SPDX-License-Identifier: GPL-3.0-only

use core::num::NonZeroU8;

use oxiflipper_design::Line;
use oxiflipper_ports::codes::Protocol;
use oxiflipper_ui::{Language, Stays};

use crate::{Heard, words};

/// Which of the lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Of {
    /// What was heard.
    Air,
    /// What was found in a recording.
    Recording,
    /// What the repeater sent again.
    Repeated,
}

/// One row, which is one remote however often it was pressed.
#[derive(Clone, Copy, Debug, Stays)]
pub(crate) struct Row {
    /// Where [`Held`](crate::Held) has the rest.
    pub at: u8,
    pub protocol: Option<Protocol>,
    tail: u16,
    pub times: u8,
    /// From 0 to 4.
    pub strength: u8,
    /// The maker, or the name that it was saved with.
    label: Option<NonZeroU8>,
    pub is_saved: bool,
    is_removed: bool,
    of: Of,
}

/// What a listening, a look into a recording and the repeater found, in the order in which it came.
#[derive(Stays)]
pub(crate) struct Rows {
    rows: [Option<Row>; Rows::MOST],
    /// Each ends with zeros.
    labels: [[u8; Rows::LABEL]; Rows::LABELS],
    is_full: bool,
}

impl Default for Rows {
    fn default() -> Self {
        Self { rows: [None; Self::MOST], labels: [[0; Self::LABEL]; Self::LABELS], is_full: false }
    }
}

impl Row {
    pub fn can_be_sent(&self) -> bool {
        self.protocol.is_none_or(Protocol::can_be_sent)
    }

    pub fn can_be_saved(&self) -> bool {
        !self.is_saved && self.protocol.is_none_or(Protocol::can_be_saved)
    }
}

impl Rows {
    pub const MOST: usize = 100;
    const LABELS: usize = 12;
    const LABEL: usize = 20;

    pub fn iter(&self, of: Of) -> impl DoubleEndedIterator<Item = &Row> {
        self.rows.iter().flatten().filter(move |row| row.of == of && !row.is_removed)
    }

    pub fn count(&self, of: Of) -> usize {
        self.iter(of).count()
    }

    pub fn get(&self, of: Of, row: usize) -> Option<&Row> {
        self.iter(of).nth(row)
    }

    pub fn with(&self, at: u8) -> Option<&Row> {
        self.rows.iter().flatten().find(|row| row.at == at)
    }

    fn change(&mut self, at: u8) -> Option<&mut Row> {
        self.rows.iter_mut().flatten().find(|row| row.at == at)
    }

    /// Its row, from the first.
    pub fn place(&self, of: Of, at: u8) -> Option<usize> {
        self.iter(of).position(|row| row.at == at)
    }

    pub const fn is_full(&self) -> bool {
        self.is_full
    }

    pub const fn fill(&mut self, is_full: bool) {
        self.is_full = is_full;
    }

    /// Says whether it is a new row.
    pub fn hear(&mut self, heard: &Heard, of: Of) -> bool {
        // From -90 dBm, where the noise ends, to -50 dBm, beside the antenna (Assumed).
        let strength = ((heard.strength.0 + 1_000) / 100).clamp(0, 4) as u8;
        if let Some(row) = self.change(heard.at).filter(|_| heard.is_again) {
            row.times = heard.times;
            (row.strength, row.tail, row.is_removed) = (strength, heard.tail, false);
            return false;
        }
        self.forget(heard.at);
        let label = heard.maker.as_ref().and_then(|maker| self.label(maker.as_str()));
        let row = Row {
            at: heard.at,
            protocol: heard.protocol,
            tail: heard.tail,
            times: heard.times,
            strength,
            label,
            is_saved: heard.is_saved,
            is_removed: false,
            of,
        };
        let place = self.rows.iter_mut().find(|place| place.is_none());
        place.is_some_and(|place| {
            *place = Some(row);
            true
        })
    }

    /// Its place has something else now. The others stay in their order.
    pub fn forget(&mut self, at: u8) {
        if let Some(place) = self.rows.iter().position(|row| row.is_some_and(|row| row.at == at)) {
            self.rows[place] = None;
            self.rows[place..].rotate_left(1);
        }
    }

    /// The other one was the same remote. What the person called it stays.
    pub fn join(&mut self, into: u8, gone: u8, times: u8) {
        let name = self.with(gone).filter(|gone| gone.is_saved).map(|gone| gone.label);
        if let Some(row) = self.change(into) {
            row.times = times;
            if let Some(label) = name {
                (row.is_saved, row.label) = (true, label);
            }
        }
    }

    pub fn forget_all(&mut self, of: Of) {
        while let Some(at) = self.rows.iter().flatten().find(|row| row.of == of).map(|row| row.at) {
            self.forget(at);
        }
    }

    pub fn remove(&mut self, at: u8, is_removed: bool) {
        if let Some(row) = self.change(at) {
            row.is_removed = is_removed;
        }
    }

    /// It has a name of its own from now on.
    pub fn save(&mut self, at: u8, name: &str) {
        let label = self.label(name);
        if let Some(row) = self.change(at) {
            (row.is_saved, row.label) = (true, label);
        }
    }

    /// Its maker, which nobody knew when it came. A name of its own stays.
    pub fn make(&mut self, at: u8, maker: &str) {
        let label = self.label(maker);
        if let Some(row) = self.change(at).filter(|row| !row.is_saved) {
            row.label = label;
        }
    }

    /// Where this text is. Without room there is none, and the row says its kind.
    fn label(&mut self, text: &str) -> Option<NonZeroU8> {
        let mut label = [0; Self::LABEL];
        let text = &text[..text.floor_char_boundary(Self::LABEL)];
        label[..text.len()].copy_from_slice(text.as_bytes());
        let at = self.labels.iter().position(|other| *other == label || other[0] == 0)?;
        self.labels[at] = label;
        NonZeroU8::new(at as u8 + 1)
    }

    fn text_of(&self, label: NonZeroU8) -> Option<&str> {
        let label = self.labels.get(usize::from(label.get()) - 1)?;
        let end = label.iter().position(|byte| *byte == 0).unwrap_or(label.len());
        str::from_utf8(&label[..end]).ok()
    }

    /// "Princeton 3F01", "Doorhan 3F01", or the name that the person gave.
    pub fn name(&self, row: &Row, language: Language) -> Line {
        let label = row.label.and_then(|label| self.text_of(label));
        match (label, row.protocol) {
            (Some(name), _) if row.is_saved => Line::of(name),
            (Some(kind), _) => named(kind, row.tail),
            (None, Some(protocol)) => named(protocol.name(), row.tail),
            (None, None) => named(words::UNKNOWN.of(language), row.tail),
        }
    }
}

fn named(kind: &str, tail: u16) -> Line {
    Line::from_format(format_args!("{kind} {tail:04X}"))
}
