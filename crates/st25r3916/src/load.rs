// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Cycles, Frame};

use crate::v;

/// An answer that the chip has no words for, as what it does to the reader's field.
///
/// Each half of a bit is either silent or full of pulses. They are worked out while they are played, because the
/// longest answer changes the line 260,000 times.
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

    /// The moments at which the data line changes, counted from the start of the answer. The first one makes it high,
    /// and the last one low.
    pub fn edges(&self) -> impl Iterator<Item = Cycles> + use<'a> {
        let (half, pulse) = match self.coding {
            Coding::A => (64, 8),
            Coding::V { is_fast: true } => (256, 16),
            Coding::V { is_fast: false } => (1024, 16),
        };
        let load = *self;
        (0..)
            .map_while(move |at| load.half(at))
            .enumerate()
            .filter(|(_, is_loaded)| *is_loaded)
            .flat_map(move |(at, _)| (0..half / pulse).map(move |edge| Cycles(at as u32 * half + edge * pulse)))
    }

    /// Whether this half of a bit has pulses. Nothing is after the last one.
    fn half(&self, at: usize) -> Option<bool> {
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
