// SPDX-License-Identifier: GPL-3.0-only

use crate::{Joined, Level, Pulse};

/// Reads and writes a code where each bit is one half low and one half high.
///
/// Which order of the halves is a 1 depends on the protocol, so a bit is the level of its first half here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Manchester {
    is_inside: bool,
}

/// How much of a bit a pulse lasts. The second half of a bit joins the first of the next when they have the same level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Width {
    Half,
    Whole,
}

/// The pulses do not fit any bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutOfStep;

impl Manchester {
    /// The next pulse starts a bit.
    pub const BETWEEN_BITS: Self = Self { is_inside: false };
    /// The next pulse starts with the second half of a bit. A code starts here when the first half of its first bit cannot
    /// be told from the silence before it.
    pub const INSIDE_BIT: Self = Self { is_inside: true };

    /// The level of the first half of a bit, once that half is over.
    pub fn feed(&mut self, level: Level, width: Width) -> Result<Option<Level>, OutOfStep> {
        match (self.is_inside, width) {
            (true, Width::Half) => {
                self.is_inside = false;
                Ok(None)
            }
            (true, Width::Whole) => Ok(Some(level)),
            (false, Width::Half) => {
                self.is_inside = true;
                Ok(Some(level))
            }
            (false, Width::Whole) => Err(OutOfStep),
        }
    }

    /// The way back: what sends these bits, where each half lasts so many microseconds.
    pub fn pulses(bits: impl IntoIterator<Item = Level>, half: u32) -> impl Iterator<Item = Pulse> {
        Joined::new(bits.into_iter().flat_map(move |first| [Pulse::new(first, half), Pulse::new(!first, half)]))
    }
}
