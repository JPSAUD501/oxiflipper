// SPDX-License-Identifier: GPL-3.0-only

//! The coding of ISO15693, which the chip does not know. As a reader, it sends and hears bits that mean nothing to it. As
//! a card, not even that.
//!
//! An empty frame is the shortest thing that each side can say. From a reader it is only the end of a frame, which asks
//! the cards of the next slot, or lets a card answer that has written. From a card it is only the start of one.

use oxiflipper_nfc::{Cycles, Frame};

use crate::Moment;

/// A reader makes a pause in one of these places at a time. The FIFO has a bit for each.
const SLOT: u32 = 128;

/// A byte of the FIFO each: how a frame with two bits to a pause starts, the four pairs, and the end.
const START: u8 = 0x21;
const PAIRS: [u8; 4] = [0x02, 0x08, 0x20, 0x80];
const END: u8 = 0x04;

/// What a card says, a bit for each half: how its frame starts and how it ends.
const ANSWER_START: u8 = 0b10111;
const ANSWER_END: u8 = 0b11101;
const MARK: usize = 5;

/// How many bytes of the FIFO a question takes.
pub(crate) fn question_length(frame: &Frame) -> usize {
    match frame.bytes().len() {
        0 => 1,
        bytes => bytes * 4 + 2,
    }
}

/// One of them.
pub(crate) fn question(frame: &Frame, at: usize) -> u8 {
    let pair = at.checked_sub(1).and_then(|at| frame.bytes().get(at / 4).map(|byte| byte >> (at % 4 * 2) & 3));
    match pair {
        Some(pair) => PAIRS[usize::from(pair)],
        None if at == 0 && !frame.bytes().is_empty() => START,
        None => END,
    }
}

/// Half a bit of an answer.
pub(crate) fn half(frame: &Frame, at: usize) -> Option<bool> {
    let mark = |mark: u8, at: usize| (at < MARK).then(|| mark >> at & 1 != 0);
    let Some(at) = at.checked_sub(MARK) else { return mark(ANSWER_START, at) };
    match frame.bit(at / 2) {
        Some(bit) => Some(bit == (at % 2 == 1)),
        None if frame.bits() == 0 => None,
        None => mark(ANSWER_END, at - frame.bits() * 2),
    }
}

/// Puts an answer together from the halves of bits that the chip heard.
#[derive(Default)]
pub(crate) struct Answer {
    /// Those that wait for enough of the others, the first one lowest.
    halves: u16,
    count: u32,
    stage: Stage,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Start,
    Bits,
    Over,
    Broken,
}

impl Answer {
    pub fn push(&mut self, byte: u8, frame: &mut Frame) {
        self.halves |= u16::from(byte) << self.count;
        self.count += 8;
        while self.count >= 8 {
            let taken = match self.stage {
                Stage::Start if self.halves as u8 & 0x1F == ANSWER_START => {
                    self.stage = Stage::Bits;
                    MARK as u32
                }
                Stage::Bits if self.halves as u8 == ANSWER_END => {
                    self.stage = Stage::Over;
                    8
                }
                Stage::Bits if matches!(self.halves & 3, 1 | 2) => {
                    frame.push_bit(self.halves & 3 == 2);
                    2
                }
                Stage::Over => 8,
                Stage::Start | Stage::Bits | Stage::Broken => {
                    self.stage = Stage::Broken;
                    8
                }
            };
            self.halves >>= taken;
            self.count -= taken;
        }
    }

    /// Whether it is an answer, now that there is no more of it.
    pub fn finish(mut self, frame: &mut Frame) -> bool {
        // The chip stops when it is quiet, which can be before the last byte is full.
        if self.stage == Stage::Bits && !frame.bytes().is_empty() {
            self.push(0, frame);
        }
        match self.stage {
            Stage::Over => frame.is_whole(),
            Stage::Bits => frame.bytes().is_empty(),
            Stage::Start | Stage::Broken => false,
        }
    }
}

/// Puts a question together from the pauses that a reader makes, in both ways that there are to do that.
#[derive(Default)]
pub(crate) enum Question {
    #[default]
    Quiet,
    /// The first pause, which is a start, or an end and nothing else.
    Opened(Moment),
    /// Two bits to a pause. The next pair starts here.
    Pairs(Moment),
    /// A byte to a pause.
    Bytes(Moment),
    /// It is none, and lasts until there was no pause for a while after this one.
    Lost(Moment),
}

impl Question {
    /// The question that ends with this pause is in the frame. It says when that one is over.
    pub fn pause(&mut self, at: Moment, frame: &mut Frame) -> Option<Moment> {
        let slot = |start: Moment| at.since(start).0.wrapping_add(SLOT / 2) / SLOT;
        // Each pause says again where the slots are, because the clock of the reader is not ours.
        let start_after = |slots: u32| at.plus(Cycles(slots * SLOT));
        let (next, value) = match *self {
            Self::Quiet => {
                frame.clear();
                (Self::Opened(at), None)
            }
            Self::Opened(start) => match slot(start) {
                5 => (Self::Pairs(start_after(3)), None),
                7 => (Self::Bytes(start_after(1)), None),
                _ => (Self::Lost(at), None),
            },
            Self::Pairs(start) | Self::Bytes(start) if slot(start) == 2 && frame.is_whole() => {
                *self = Self::Quiet;
                return Some(end(at));
            }
            Self::Pairs(start) => match slot(start) {
                slot @ (1 | 3 | 5 | 7) => (Self::Pairs(start_after(8 - slot)), Some((slot / 2, 2))),
                _ => (Self::Lost(at), None),
            },
            // Two of these can be so far apart that half a slot of difference between the clocks is nothing unusual. The
            // places are two slots apart, so a whole one does no harm.
            Self::Bytes(start) => match at.since(start).0 / (2 * SLOT) {
                byte @ 0..=255 => (Self::Bytes(start_after(511 - 2 * byte)), Some((byte, 8))),
                _ => (Self::Lost(at), None),
            },
            Self::Lost(_) => (Self::Lost(at), None),
        };
        *self = next;
        if let Some((bits, count)) = value {
            frame.push_bits(bits as u8, count);
        }
        None
    }

    /// Until when the next pause comes, if this goes on.
    pub fn until(&self) -> Option<Moment> {
        let (from, slots) = match *self {
            Self::Quiet => return None,
            Self::Opened(start) | Self::Pairs(start) => (start, 9),
            Self::Bytes(start) => (start, 513),
            Self::Lost(last) => (last, 16),
        };
        Some(from.plus(Cycles(slots * SLOT)))
    }

    /// There was none until then. After a single one, that was all of the question, and it says when it was over.
    pub fn give_up(&mut self) -> Option<Moment> {
        match core::mem::take(self) {
            Self::Opened(at) => Some(end(at)),
            _ => None,
        }
    }
}

/// The time for the answer runs from the end of the last pause.
const fn end(pause: Moment) -> Moment {
    pause.plus(Cycles(SLOT))
}
