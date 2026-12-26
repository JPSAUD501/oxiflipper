// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use core::ops::Not;

use oxiflipper_stays::Stays;

/// High is when the light is on, the radio sends, or the field is loaded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Low,
    High,
}

/// How long a signal stays at one level, in microseconds. It takes four bytes, because a job may hold a thousand of them.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub struct Pulse(u32);

const HIGH: u32 = 1 << 31;

impl Pulse {
    /// 35 minutes. A longer one becomes this one.
    pub const LONGEST: u32 = HIGH - 1;

    pub const fn new(level: Level, length: u32) -> Self {
        let length = if length > Self::LONGEST { Self::LONGEST } else { length };
        match level {
            Level::Low => Self(length),
            Level::High => Self(HIGH | length),
        }
    }

    pub const fn low(length: u32) -> Self {
        Self::new(Level::Low, length)
    }

    pub const fn high(length: u32) -> Self {
        Self::new(Level::High, length)
    }

    pub const fn level(self) -> Level {
        if self.0 & HIGH == 0 { Level::Low } else { Level::High }
    }

    pub const fn length(self) -> u32 {
        self.0 & !HIGH
    }

    /// Whether it has the length that was expected. One that is off by the whole tolerance does not, as in upstream.
    pub const fn is_near(self, expected: u32, tolerance: u32) -> bool {
        self.length().abs_diff(expected) < tolerance
    }
}

impl fmt::Debug for Pulse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}({})", self.level(), self.length())
    }
}

/// A bit that is 1 is high.
impl From<bool> for Level {
    fn from(is_high: bool) -> Self {
        if is_high { Self::High } else { Self::Low }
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
