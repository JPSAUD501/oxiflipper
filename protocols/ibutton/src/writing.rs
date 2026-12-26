// SPDX-License-Identifier: GPL-3.0-only

use crate::exchange::rom;
use crate::{Act, Answer, Exchange, Job, Op, Rom, Speed, Step};
use oxiflipper_stays::Stays;

/// A key without a number of its own, that takes one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Blank {
    Rw1990_1,
    Rw1990_2,
    Tm2004,
    Tm01x,
}

/// Writes the number of a key onto a blank.
///
/// Nothing tells one blank from another, so each way is tried in turn, and then the whole number is read back. Only that
/// says whether it worked.
#[derive(Debug)]
pub struct Writing {
    rom: Rom,
    blanks: &'static [Blank],
    now: Now,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Written {
    /// It now has the number, and it is this sort of blank.
    As(Blank),
    /// No way worked. This is the number that it has now, which may be what it had before or a part of the new one.
    Refused(Rom),
    /// There is no key, or it was taken away. If it was a blank, it may have a part of the number.
    Gone,
}

#[derive(Debug)]
enum Now {
    Telling(u8),
    ReadingBack(Exchange),
}

/// How a blank takes a number that is written one bit at a time.
struct Recipe {
    /// Opens it for writing, with a bit after it.
    open: (u8, bool),
    write: u8,
    is_inverted: bool,
    after_byte: u32,
    close: Option<(u8, bool)>,
}

const AFTER_BIT: u32 = 5_000;

const RW1990_1: Recipe =
    Recipe { open: (0xD1, false), write: 0xD5, is_inverted: true, after_byte: 30_000, close: Some((0xD1, true)) };

const RW1990_2: Recipe = Recipe { open: (0x1D, true), is_inverted: false, close: Some((0x1D, false)), ..RW1990_1 };

const TM01X: Recipe = Recipe { open: (0xC1, true), write: 0xC5, is_inverted: false, after_byte: 0, close: None };

impl Recipe {
    fn step(&self, rom: Rom, at: u8) -> Option<(Act, u32)> {
        Some(match at {
            0 | 3 => (Act::Reset, 0),
            1 => (Act::Write(self.open.0), 10),
            2 => (Act::WriteBit(self.open.1), 5_000),
            4 => (Act::Write(self.write), 0),
            5..69 => {
                let (byte, bit) = ((at - 5) / 8, (at - 5) % 8);
                let is_set = rom.0[usize::from(byte)] >> bit & 1 == 1;
                let pause = AFTER_BIT + if bit == 7 { self.after_byte } else { 0 };
                (Act::WriteBit(is_set != self.is_inverted), pause)
            }
            69 => (Act::Write(self.close?.0), 0),
            70 => (Act::WriteBit(self.close?.1), 10_000),
            _ => return None,
        })
    }
}

/// A TM2004 takes a whole byte, answers with a check of it, burns it in after one more pulse, and then says what it has.
///
/// How the check is worked out is not known, so only what it has at the end counts.
fn tm2004_step(rom: Rom, at: u8) -> Option<(Act, u32)> {
    let byte = at.checked_sub(4).map(|at| (rom.0.get(usize::from(at / 4)), at % 4));
    Some(match (at, byte) {
        (0, _) => (Act::Reset, 0),
        (1, _) => (Act::Write(0x3C), 0),
        (2 | 3, _) => (Act::Write(0), 0),
        (_, Some((Some(byte), 0))) => (Act::Write(*byte), 0),
        (_, Some((Some(_), 1))) => (Act::Read, 600),
        (_, Some((Some(_), 2))) => (Act::WriteBit(true), 50_000),
        (_, Some((Some(_), _))) => (Act::Read, 0),
        _ => return None,
    })
}

impl Blank {
    const fn speed(self) -> Speed {
        match self {
            Self::Tm01x => Speed::Tm01x,
            Self::Rw1990_1 | Self::Rw1990_2 | Self::Tm2004 => Speed::Regular,
        }
    }

    fn step(self, rom: Rom, at: u8) -> Option<Op> {
        let (act, pause) = match self {
            Self::Rw1990_1 => RW1990_1.step(rom, at),
            Self::Rw1990_2 => RW1990_2.step(rom, at),
            Self::Tm2004 => tm2004_step(rom, at),
            Self::Tm01x => TM01X.step(rom, at),
        }?;
        Some(Op { act, speed: self.speed(), pause })
    }

    /// Whether an answer in the middle says that this blank does not take the number.
    fn is_refused(self, rom: Rom, at: u8, answer: Answer) -> bool {
        match (self, answer) {
            (Self::Tm2004, Answer::Byte(byte)) if at % 4 == 3 => rom.0.get(usize::from(at / 4 - 1)) != Some(&byte),
            _ => false,
        }
    }
}

impl Writing {
    /// The blanks are tried in this order. [`Model::blanks`](crate::Model::blanks) has those of a key.
    pub const fn new(rom: Rom, blanks: &'static [Blank]) -> Self {
        Self { rom, blanks, now: Now::Telling(0) }
    }

    /// The blank that is being tried.
    pub const fn blank(&self) -> Option<Blank> {
        self.blanks.first().copied()
    }

    fn step(&mut self) -> Step<Written> {
        let (Now::Telling(at), Some(blank)) = (&self.now, self.blank()) else { return Step::Done(Written::Gone) };
        if let Some(op) = blank.step(self.rom, *at) {
            return Step::Do(op);
        }
        let mut exchange = Exchange::read_rom(blank.speed());
        let step = exchange.begin();
        self.now = Now::ReadingBack(exchange);
        self.read_back(step)
    }

    fn read_back(&mut self, step: Step<<Exchange as Job>::Outcome>) -> Step<Written> {
        let got = match step {
            Step::Do(op) => return Step::Do(op),
            Step::Done(got) => got.as_ref().map(rom),
        };
        match (self.blanks, got) {
            ([blank, ..], Some(got)) if got == self.rom => Step::Done(Written::As(*blank)),
            ([_, rest @ ..], _) if !rest.is_empty() => {
                self.blanks = rest;
                self.now = Now::Telling(0);
                self.step()
            }
            (_, got) => Step::Done(got.map_or(Written::Gone, Written::Refused)),
        }
    }
}

impl Job for Writing {
    type Outcome = Written;

    /// Starts again with the blank that it was at.
    fn begin(&mut self) -> Step<Written> {
        self.now = Now::Telling(0);
        self.step()
    }

    fn go_on(&mut self, answer: Answer) -> Step<Written> {
        match (&mut self.now, self.blanks.first()) {
            (Now::Telling(0), _) if matches!(answer, Answer::Present(false) | Answer::Held) => {
                return Step::Done(Written::Gone);
            }
            // Past its end, which leads to the number that it has now.
            (Now::Telling(at), Some(blank)) if blank.is_refused(self.rom, *at, answer) => *at = u8::MAX,
            (Now::Telling(at), _) => *at += 1,
            (Now::ReadingBack(exchange), _) => {
                let step = exchange.go_on(answer);
                return self.read_back(step);
            }
        }
        self.step()
    }
}
