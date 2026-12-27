// SPDX-License-Identifier: GPL-3.0-only

//! A log, which can be longer than anything there is room for. So only the values that matter are kept of each signal.

use oxiflipper_can::{Side, Signal, log::Entry};
use oxiflipper_design::Line;
use oxiflipper_kit::{Files, Trouble};

use crate::kept::{Kept, ROOM};

/// How many bytes are read at once.
const PIECE: usize = 1024;
/// The longest line that counts, one of CAN FD with 64 bytes, has room.
const LONGEST: usize = 192;

/// A number as it was in a message, and when. The time is in microseconds from the first message on.
#[derive(Clone, Copy)]
pub struct Sample {
    pub raw: u64,
    pub time: u64,
}

/// What the log says of one signal.
#[derive(Clone, Copy)]
pub struct Seen {
    pub count: u32,
    /// How many were under Min or over Max.
    pub outside: u32,
    pub last: Sample,
    pub least: Sample,
    pub most: Sample,
}

/// The lines, by what they had.
#[derive(Clone, Copy)]
pub struct Counts {
    pub messages: u32,
    pub requests: u32,
    pub fd: u32,
    pub others: u32,
}

impl Counts {
    const NONE: Self = Self { messages: 0, requests: 0, fd: 0, others: 0 };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// There is no log.
    Closed,
    Running,
    /// The person stopped it, and it can go on.
    Stopped,
    Over,
}

pub struct Reading {
    pub file: Line,
    size: u32,
    from: u32,
    line: [u8; LONGEST],
    /// It goes on past the room when the line is longer.
    length: usize,
    /// When the first message was.
    start: Option<u64>,
    pub state: State,
    pub counts: Counts,
    /// In the order of [`Kept`], which does not change meanwhile.
    seen: [Option<Seen>; ROOM],
}

impl Reading {
    pub const CLOSED: Self = Self {
        file: Line::new(),
        size: 0,
        from: 0,
        line: [0; LONGEST],
        length: 0,
        start: None,
        state: State::Closed,
        counts: Counts::NONE,
        seen: [None; ROOM],
    };

    pub fn begin(&mut self, files: &mut dyn Files, file: &Line) -> Result<(), Trouble> {
        self.state = State::Closed;
        self.size = files.size(file.as_str())?;
        self.file.clone_from(file);
        (self.from, self.length, self.start, self.counts) = (0, 0, None, Counts::NONE);
        self.seen.fill(None);
        self.state = State::Running;
        Ok(())
    }

    /// It, when there is a log.
    pub fn open(&self) -> Option<&Self> {
        (self.state != State::Closed).then_some(self)
    }

    pub fn open_mut(&mut self) -> Option<&mut Self> {
        (self.state != State::Closed).then_some(self)
    }

    pub const fn close(&mut self) {
        self.state = State::Closed;
    }

    pub fn percent(&self) -> u8 {
        (u64::from(self.from) * 100 / u64::from(self.size.max(1))).min(100) as u8
    }

    /// Of the signal in this place.
    pub fn seen(&self, at: usize) -> Option<&Seen> {
        self.seen.get(at)?.as_ref()
    }

    /// Reads a piece more.
    pub fn go_on(&mut self, files: &mut dyn Files, kept: &Kept) -> Result<(), Trouble> {
        let mut piece = [0; PIECE];
        let count = files.read(self.file.as_str(), self.from, &mut piece)?;
        self.from += count as u32;
        for byte in &piece[..count] {
            if *byte == b'\n' {
                self.take(kept);
            } else {
                if let Some(place) = self.line.get_mut(self.length) {
                    *place = *byte;
                }
                self.length += 1;
            }
        }
        if count == 0 {
            self.take(kept);
            self.state = State::Over;
        }
        Ok(())
    }

    /// Takes the line that has ended.
    fn take(&mut self, kept: &Kept) {
        let length = core::mem::take(&mut self.length);
        let counts = &mut self.counts;
        let (time, message) = match self.line.get(..length).map_or(Entry::Other, Entry::read) {
            Entry::Message { time, message } => (time, message),
            Entry::Request => return counts.requests += 1,
            Entry::Fd => return counts.fd += 1,
            Entry::Other => return counts.others += 1,
            Entry::Empty => return,
        };
        counts.messages += 1;
        let time = time.saturating_sub(*self.start.get_or_insert(time));
        for (signal, seen) in kept.signals().zip(&mut self.seen) {
            if let Some(raw) = signal.raw(&message) {
                let sample = Sample { raw, time };
                let new = Seen { count: 0, outside: 0, last: sample, least: sample, most: sample };
                seen.get_or_insert(new).take(signal, sample);
            }
        }
    }
}

impl Seen {
    fn take(&mut self, signal: &Signal, sample: Sample) {
        let amount = signal.amount(sample.raw);
        self.count += 1;
        self.outside += u32::from(signal.side(amount) != Side::Within);
        self.last = sample;
        if amount < signal.amount(self.least.raw) {
            self.least = sample;
        }
        if amount > signal.amount(self.most.raw) {
            self.most = sample;
        }
    }
}
