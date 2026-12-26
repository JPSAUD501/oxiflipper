// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Cycles, Frame};

use crate::v;

/// An answer that the chip has no words for, as what it does to the reader's field.
///
/// Each half of a bit is either silent or full of pulses. Whoever plays it works them out meanwhile, because the longest
/// answer changes the line 260,000 times.
#[derive(Clone, Copy, Debug)]
pub struct Load<'a> {
    frame: &'a Frame,
    coding: Coding,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Coding {
    /// ISO14443 type A at 106 kbit/s.
    A,
    /// ISO15693 with one subcarrier, at 26 kbit/s or at 7.
    V { is_fast: bool },
}

impl<'a> Load<'a> {
    pub(crate) const fn new(frame: &'a Frame, coding: Coding) -> Self {
        Self { frame, coding }
    }

    /// How long half a bit is.
    pub const fn half_length(&self) -> Cycles {
        match self.coding {
            Coding::A => Cycles(64),
            Coding::V { is_fast: true } => Cycles(256),
            Coding::V { is_fast: false } => Cycles(1024),
        }
    }

    /// How long the data line is high for a pulse, and low after it. A half with pulses begins with one, and has nothing
    /// but whole ones.
    pub const fn pulse(&self) -> Cycles {
        match self.coding {
            Coding::A => Cycles(8),
            Coding::V { .. } => Cycles(16),
        }
    }

    /// Whether this half of a bit has pulses. The first one has, and nothing is after the last one.
    pub fn half(&self, at: usize) -> Option<bool> {
        let is_second = at % 2 == 1;
        match self.coding {
            Coding::A => Some(self.bit_a(at / 2)? != is_second),
            Coding::V { .. } => v::half(self.frame, at),
        }
    }

    /// The bits of type A: a one to start, and the parity after each byte.
    fn bit_a(&self, at: usize) -> Option<bool> {
        let Some(at) = at.checked_sub(1) else { return Some(true) };
        match at % 9 {
            8 => self.frame.parity(at / 9),
            bit => self.frame.bit(at / 9 * 8 + bit),
        }
    }
}
