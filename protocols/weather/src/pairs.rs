// SPDX-License-Identifier: GPL-3.0-only

//! How most sensors send a bit: a high pulse and a low one, whose lengths say which bit it is.
//!
//! What differs is data, so all of them share the same few instructions.

/// A high pulse and the low one after it, in microseconds. What does not fit lasts as long as fits.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub high: u16,
    pub low: u16,
}

/// How long a pulse may be. Both ends count.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    shortest: u16,
    longest: u16,
}

impl Window {
    pub const ANY: Self = Self::from(0);
    /// For a message that has no preamble.
    pub const NONE: Self = Self::between(1, 0);

    /// Around a length. One that is off by the whole tolerance does not count, as in upstream.
    pub const fn near(expected: u16, tolerance: u16) -> Self {
        Self { shortest: expected - tolerance + 1, longest: expected + tolerance - 1 }
    }

    pub const fn between(shortest: u16, longest: u16) -> Self {
        Self { shortest, longest }
    }

    pub const fn from(shortest: u16) -> Self {
        Self { shortest, longest: u16::MAX }
    }

    pub const fn has(self, length: u16) -> bool {
        self.shortest <= length && length <= self.longest
    }
}

/// The windows of a pair, the high one first.
pub type Windows = [Window; 2];

/// How a message is recognized.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// The pair that is repeated before a message. Where the messages follow each other, it also ends the one before.
    pub preamble: Windows,
    /// How often the preamble comes, at least and at most.
    pub times: [u8; 2],
    pub start: Start,
    pub cells: Cells,
    pub end: End,
}

/// What comes after the preamble.
#[derive(Clone, Copy, Debug)]
pub enum Start {
    Bits,
    /// One pair that is no bit.
    Mark(Windows),
    /// A first bit with other lengths than the rest.
    Bit {
        zero: Windows,
        one: Windows,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum Cells {
    /// Where a pair fits both, it is a zero.
    Each { zero: Windows, one: Windows },
    /// Both pulses together last this long, and the longer one says which bit it is: a one when it is the high one.
    Longer(Window),
}

#[derive(Clone, Copy, Debug)]
pub enum End {
    /// One of these pairs comes instead of a bit.
    After(&'static [Windows]),
    /// The low pulse of the last bit runs into the pause. Its high pulse still says which bit it is.
    Into(Window),
    /// Nothing marks it, so it is over with this bit.
    At(u8),
}

/// The bits of a message, the first of them highest.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Frame {
    pub bits: u128,
    pub count: u8,
}

/// What is remembered of a message while it comes.
#[derive(Clone, Copy, Debug)]
pub enum Hearing {
    /// After so many pairs of the preamble.
    Waiting(u8),
    Bits(Frame),
}

impl Default for Hearing {
    fn default() -> Self {
        Self::Waiting(0)
    }
}

impl Frame {
    /// None when there are more than any sensor sends.
    fn with(self, bit: bool) -> Option<Self> {
        let count = self.count + 1;
        (u32::from(count) <= u128::BITS).then_some(Self { bits: self.bits << 1 | u128::from(bit), count })
    }
}

impl Hearing {
    pub fn hear(&mut self, shape: &Shape, pair: Pair) -> Option<Frame> {
        let (count, over) = match *self {
            Self::Waiting(count) => (count, None),
            Self::Bits(frame) => match shape.next(frame, pair) {
                Next::Bit(frame) => {
                    *self = Self::Bits(frame);
                    return None;
                }
                Next::Over(frame) => (0, Some(frame)),
                Next::Lost => (0, None),
            },
        };
        *self = shape.wait(count, pair);
        over
    }
}

enum Next {
    Bit(Frame),
    Over(Frame),
    Lost,
}

fn fits(windows: Windows, pair: Pair) -> bool {
    windows[0].has(pair.high) && windows[1].has(pair.low)
}

fn bit_of(zero: Windows, one: Windows, pair: Pair) -> Option<bool> {
    let is_zero = fits(zero, pair);
    (is_zero || fits(one, pair)).then_some(!is_zero)
}

impl Shape {
    /// What a pair is outside of a message, after so many of the preamble.
    fn wait(&self, count: u8, pair: Pair) -> Hearing {
        if fits(self.preamble, pair) {
            return Hearing::Waiting(count.saturating_add(1));
        }
        let [least, most] = self.times;
        if !(least..=most).contains(&count) {
            return Hearing::Waiting(0);
        }
        let first = match self.start {
            Start::Mark(mark) if fits(mark, pair) => return Hearing::Bits(Frame::default()),
            Start::Mark(_) => None,
            Start::Bits => self.cells.bit(pair),
            Start::Bit { zero, one } => bit_of(zero, one, pair),
        };
        first.map_or(Hearing::Waiting(0), |bit| Hearing::Bits(Frame { bits: bit.into(), count: 1 }))
    }

    fn next(&self, frame: Frame, pair: Pair) -> Next {
        let last = match self.end {
            End::After(ends) if ends.iter().any(|end| fits(*end, pair)) => return Next::Over(frame),
            End::Into(pause) if pause.has(pair.low) => {
                let bit = self.cells.bit_of_high(pair.high);
                return bit.and_then(|bit| frame.with(bit)).map_or(Next::Lost, Next::Over);
            }
            End::At(count) => Some(count),
            End::After(_) | End::Into(_) => None,
        };
        match self.cells.bit(pair).and_then(|bit| frame.with(bit)) {
            None => Next::Lost,
            Some(frame) if last == Some(frame.count) => Next::Over(frame),
            Some(frame) => Next::Bit(frame),
        }
    }
}

impl Cells {
    fn bit(&self, pair: Pair) -> Option<bool> {
        match self {
            Self::Each { zero, one } => bit_of(*zero, *one, pair),
            Self::Longer(both) => both.has(pair.high.saturating_add(pair.low)).then_some(pair.high > pair.low),
        }
    }

    fn bit_of_high(&self, high: u16) -> Option<bool> {
        match self {
            Self::Each { zero, one } => {
                let is_zero = zero[0].has(high);
                (is_zero || one[0].has(high)).then_some(!is_zero)
            }
            Self::Longer(_) => None,
        }
    }
}
