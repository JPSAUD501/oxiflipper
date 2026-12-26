// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Not;

/// What a job wants next. Whoever has the pins does it, and then asks again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step<'a, T> {
    /// Take the pins, or change how they are held: RESET at this level, then the clock line low, and so many clocks in a
    /// second from now on. It is SPI mode 0 with the highest bit first.
    Take { reset: Level, clock: u32 },
    /// Drive RESET to this level.
    Reset(Level),
    /// Leave everything as it is for at least so many milliseconds.
    Wait(u16),
    /// Send these bytes and read as many at the same time. Those are given to the next `step`, which gets nothing after
    /// any other step. There are [`LONGEST_EXCHANGE`] at most.
    Exchange(&'a [u8]),
    /// This is in the chip, from this address on. It is for whoever started the job.
    Content { at: u32, bytes: &'a [u8] },
    /// Let go of all pins.
    Release,
    /// It is over, and how it ended.
    Done(T),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Low,
    High,
}

/// The most bytes of one [`Step::Exchange`].
pub const LONGEST_EXCHANGE: usize = 128;

impl<'a, T> Step<'a, T> {
    /// The same step of a job that ends with something else. None when this is the end.
    pub(crate) fn of<U>(self) -> Option<Step<'a, U>> {
        Some(match self {
            Self::Take { reset, clock } => Step::Take { reset, clock },
            Self::Reset(level) => Step::Reset(level),
            Self::Wait(milliseconds) => Step::Wait(milliseconds),
            Self::Exchange(bytes) => Step::Exchange(bytes),
            Self::Content { at, bytes } => Step::Content { at, bytes },
            Self::Release => Step::Release,
            Self::Done(_) => return None,
        })
    }
}

impl Not for Level {
    type Output = Self;

    fn not(self) -> Self {
        match self {
            Self::Low => Self::High,
            Self::High => Self::Low,
        }
    }
}
