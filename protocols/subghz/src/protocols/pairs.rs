// SPDX-License-Identifier: GPL-3.0-only

//! What many remotes have in common: each bit is two pulses, one of either level, and their lengths say which bit it is.
//! How such a code starts is up to each protocol.

use core::mem;

use oxiflipper_signal::{Level, Pulse};

use super::Bits;
use crate::sender::Find;

/// How the bits of a protocol sound.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pairs {
    /// The level that each bit starts with.
    pub first: Level,
    pub zero: [Span; 2],
    pub one: [Span; 2],
    pub end: End,
    /// How many bits belong to the number. More of them only count.
    pub kept: u8,
}

/// How long a pulse is, and how far off it may be, in microseconds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    length: u16,
    tolerance: u16,
}

/// A pulse that is at least this long is not one of a bit, but the end of the code.
#[derive(Clone, Copy, Debug)]
pub(crate) enum End {
    /// Where a bit would start.
    First(u16),
    /// Where the second pulse of a bit would be.
    Second(u16),
}

/// How far a code was read.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Reading {
    /// The length of the first pulse of a bit, or 0 before it.
    first: u32,
    pub bits: Bits,
}

pub(crate) enum Heard {
    More,
    /// No bit sounds like that.
    Wrong,
    /// These are all the bits.
    End(Bits),
}

impl Span {
    pub const fn new(length: u16, tolerance: u16) -> Self {
        Self { length, tolerance }
    }

    const fn has(self, length: u32) -> bool {
        length.abs_diff(self.length as u32) < self.tolerance as u32
    }
}

impl Reading {
    /// For a code that has already started with this pulse.
    pub fn after(pulse: Pulse) -> Self {
        // No bit has a pulse of no length, and neither one of this length.
        Self { first: pulse.length().max(1), bits: Bits::EMPTY }
    }
}

impl Pairs {
    /// The levels need no look here: the receiver starts everyone over when one of them comes twice.
    // One copy of it for all protocols, because flash is what runs out. It is only called inside a code.
    #[inline(never)]
    pub fn hear(&self, reading: &mut Reading, pulse: Pulse) -> Heard {
        let length = pulse.length();
        let first = mem::take(&mut reading.first);
        let is_over = match self.end {
            End::First(end) => first == 0 && length >= end.into(),
            End::Second(end) => first != 0 && length >= end.into(),
        };
        if is_over {
            return Heard::End(reading.bits);
        }
        if first == 0 {
            reading.first = length.max(1);
            return Heard::More;
        }
        let is = |[one, other]: [Span; 2]| one.has(first) && other.has(length);
        let bit = is(self.one);
        if !bit && !is(self.zero) {
            return Heard::Wrong;
        }
        if reading.bits.count() < self.kept {
            reading.bits.push(bit)
        } else {
            reading.bits.skip()
        }
        Heard::More
    }

    /// The pulses of the lowest bits of a number.
    pub fn send(&self, find: &mut Find, number: u64, bits: u8) -> Option<Pulse> {
        let pulses = |[one, other]: [Span; 2]| {
            [Pulse::new(self.first, one.length.into()), Pulse::new(!self.first, other.length.into())]
        };
        find.pairs(number, bits.into(), pulses(self.zero), pulses(self.one))
    }
}
