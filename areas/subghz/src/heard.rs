// SPDX-License-Identifier: GPL-3.0-only

use core::num::NonZeroU8;

use oxiflipper_design::{Icon, Line};
use oxiflipper_ports::codes::Strength;
use oxiflipper_ui::{Stays, settings::Settings};

use crate::{Gist, Heard, say};

/// Which of the lists. Two bits are enough for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Of {
    /// What was heard.
    Air,
    /// What was found in a recording.
    Recording,
    /// What the repeater sent again.
    Repeated,
    /// What another work knew while it was about something else: the remote in a recording, and the old one of a lesson.
    Beside,
}

/// One row, which is one remote however often it was pressed.
#[derive(Clone, Copy, Debug, Stays)]
pub(crate) struct Row {
    /// Where [`Held`](crate::Held) has the rest.
    pub at: u8,
    pub gist: Gist,
    pub times: u8,
    /// The maker, the start of the text of a page, or the name that it was saved with.
    label: Option<NonZeroU8>,
    marks: Marks,
}

/// How strong that is, from 0 to 4: from -90 dBm, where the noise ends, to -50 dBm, beside the antenna (Assumed).
pub(crate) fn bars(strength: Strength) -> u8 {
    (strength.0.saturating_add(1_000) / 100).clamp(0, 4) as u8
}

/// How strong it was in the lowest three bits, then which list it is in, and what the person did with it.
#[derive(Clone, Copy, Debug, Stays)]
struct Marks(u8);

impl Marks {
    const STRENGTH: u8 = 7;
    const OF: u8 = 3 << 3;
    const SAVED: u8 = 1 << 5;
    const REMOVED: u8 = 1 << 6;

    const fn list(of: Of) -> u8 {
        (of as u8) << 3
    }

    const fn has(self, mark: u8) -> bool {
        self.0 & mark != 0
    }

    fn set(&mut self, mark: u8, is_on: bool) {
        self.0 = if is_on { self.0 | mark } else { self.0 & !mark };
    }

    const fn is_in(self, of: Of) -> bool {
        self.0 & Self::OF == Self::list(of)
    }

    fn hear(&mut self, strength: Strength) {
        self.0 = self.0 & !Self::STRENGTH | bars(strength);
    }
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
    /// From 0 to 4.
    pub const fn strength(&self) -> u8 {
        self.marks.0 & Marks::STRENGTH
    }

    pub const fn is_saved(&self) -> bool {
        self.marks.has(Marks::SAVED)
    }

    /// What kind of thing it is: a remote that always says the same, one whose code is another one with each press, a
    /// signal that nobody knows, or what only tells something.
    pub const fn icon(&self) -> Icon {
        match self.gist {
            Gist::Remote { protocol, .. } if protocol.is_rolling() => Icon::Turn,
            Gist::Remote { .. } => Icon::Remote,
            Gist::Unknown { .. } => Icon::Radio,
            Gist::Weather { .. } => Icon::Air,
            Gist::Tire { .. } => Icon::Car,
            Gist::Page { .. } => Icon::Phone,
        }
    }

    pub fn can_be_sent(&self) -> bool {
        match self.gist {
            Gist::Remote { protocol, .. } => protocol.can_be_sent(),
            Gist::Unknown { .. } => true,
            Gist::Weather { .. } | Gist::Tire { .. } | Gist::Page { .. } => false,
        }
    }

    pub fn can_be_saved(&self) -> bool {
        !self.is_saved() && !matches!(self.gist, Gist::Remote { protocol, .. } if !protocol.can_be_saved())
    }
}

impl Rows {
    pub const MOST: usize = 100;
    const LABELS: usize = 16;
    /// Room for `Princeton 25-12-2026 14.32`. Of a longer one the list has the beginning.
    const LABEL: usize = 26;

    pub fn iter(&self, of: Of) -> impl DoubleEndedIterator<Item = &Row> {
        self.rows.iter().flatten().filter(move |row| row.marks.is_in(of) && !row.marks.has(Marks::REMOVED))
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
        if let Some(row) = self.change(heard.at).filter(|_| heard.is_again) {
            row.times = heard.times;
            row.gist = heard.gist;
            row.marks.hear(heard.strength);
            row.marks.set(Marks::REMOVED, false);
            if row.is_saved() && !heard.is_saved {
                // A sensor says something else than what its file has.
                row.marks.set(Marks::SAVED, false);
                row.label = None;
            }
            return false;
        }
        self.forget(heard.at);
        let label = heard.maker.as_ref().and_then(|maker| self.label(maker.as_str()));
        let mut marks = Marks(Marks::list(of));
        marks.hear(heard.strength);
        marks.set(Marks::SAVED, heard.is_saved);
        let row = Row { at: heard.at, gist: heard.gist, times: heard.times, label, marks };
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
        let name = self.with(gone).filter(|gone| gone.is_saved()).map(|gone| gone.label);
        if let Some(row) = self.change(into) {
            row.times = times;
            if let Some(label) = name {
                row.marks.set(Marks::SAVED, true);
                row.label = label;
            }
        }
    }

    pub fn forget_all(&mut self, of: Of) {
        while let Some(at) = self.rows.iter().flatten().find(|row| row.marks.is_in(of)).map(|row| row.at) {
            self.forget(at);
        }
    }

    /// One that the person removed, and that is still in its place.
    pub fn removed(&self) -> Option<u8> {
        self.rows.iter().flatten().find(|row| row.marks.has(Marks::REMOVED)).map(|row| row.at)
    }

    pub fn remove(&mut self, at: u8, is_removed: bool) {
        if let Some(row) = self.change(at) {
            row.marks.set(Marks::REMOVED, is_removed);
        }
    }

    /// It has a name of its own from now on.
    pub fn save(&mut self, at: u8, name: &str) {
        let label = self.label(name);
        if let Some(row) = self.change(at) {
            row.marks.set(Marks::SAVED, true);
            row.label = label;
        }
    }

    /// Its maker, which nobody knew when it came. A name of its own stays.
    pub fn make(&mut self, at: u8, maker: &str) {
        let label = self.label(maker);
        if let Some(row) = self.change(at).filter(|row| !row.is_saved()) {
            row.label = label;
        }
    }

    /// Where this text is. Without room there is none, and the row says its kind.
    fn label(&mut self, text: &str) -> Option<NonZeroU8> {
        let mut label = [0; Self::LABEL];
        let text = &text[..text.floor_char_boundary(Self::LABEL)];
        label[..text.len()].copy_from_slice(text.as_bytes());
        let is_used = |at: usize| {
            let mut labels = self.rows.iter().flatten().filter_map(|row| row.label);
            labels.any(|label| usize::from(label.get()) == at + 1)
        };
        let known = self.labels.iter().position(|other| *other == label);
        let at = known.or_else(|| (0..Self::LABELS).find(|at| !is_used(*at)))?;
        self.labels[at] = label;
        NonZeroU8::new(at as u8 + 1)
    }

    fn text_of(&self, label: NonZeroU8) -> Option<&str> {
        let label = self.labels.get(usize::from(label.get()) - 1)?;
        let end = label.iter().position(|byte| *byte == 0).unwrap_or(label.len());
        str::from_utf8(&label[..end]).ok()
    }

    /// "Princeton 3F01", "Doorhan 3F01", "21.4 °C 45% Nexus-TH", or the name that the person gave.
    pub fn name(&self, row: &Row, settings: &Settings) -> Line {
        let label = row.label.and_then(|label| self.text_of(label));
        match label {
            Some(name) if row.is_saved() => Line::of(name),
            label => say::gist(&row.gist, label, settings),
        }
    }
}
