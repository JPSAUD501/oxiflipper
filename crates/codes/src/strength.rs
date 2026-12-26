// SPDX-License-Identifier: GPL-3.0-only

//! What is decided by how loud the radio hears something. Whoever listens asks the radio ten times each second.

use oxiflipper_files::Decimal;
use oxiflipper_stays::Stays;

/// How loud a signal is, in tenths of a dBm. All of them are negative, and noise is near -100 dBm.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub struct Strength(pub i16);

/// How well a packet could be read, from 0, which is the best, to 127, as the radio counts it. A loud signal that others
/// disturb is a bad one, so whoever looks for the best place shows both.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Quality(pub u8);

/// Leaves the silence between two signals out of a recording.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    threshold: Option<Strength>,
    /// How often in a row it was not loud enough.
    quiet: u8,
}

/// Goes from one frequency to the next until something is heard.
#[derive(Clone, Copy, Debug)]
pub struct Hopper {
    count: usize,
    at: usize,
    threshold: Strength,
    /// How often it still stays where it is.
    stay: u8,
}

impl Strength {
    /// What upstream has as a number with a point.
    pub(crate) const fn from_decimal(Decimal(millionths): Decimal) -> Self {
        let tenths = millionths / 100_000;
        Self(if tenths < i16::MIN as i64 {
            i16::MIN
        } else if tenths > 0 {
            0
        } else {
            tenths as i16
        })
    }

    pub(crate) const fn decimal(self) -> Decimal {
        Decimal(self.0 as i64 * 100_000)
    }
}

impl Gate {
    /// After one second it closes.
    const PATIENCE: u8 = 10;

    /// Without a threshold it is always open.
    pub const fn new(threshold: Option<Strength>) -> Self {
        Self { threshold, quiet: Self::PATIENCE }
    }

    /// Whether what is heard now belongs into the recording.
    pub fn is_open(&mut self, strength: Strength) -> bool {
        let Some(threshold) = self.threshold else { return true };
        self.quiet = if strength < threshold { (self.quiet + 1).min(Self::PATIENCE) } else { 0 };
        self.quiet < Self::PATIENCE
    }
}

impl Hopper {
    /// One second. A remote says its code again in that time.
    const STAY: u8 = 10;

    /// Goes through this many frequencies. It stays on one where something is louder than the threshold.
    pub const fn new(count: usize, threshold: Strength) -> Self {
        Self { count, at: 0, threshold, stay: 0 }
    }

    /// Which frequency to go to, as its place in the list. The receiver has to be reset there.
    pub fn next(&mut self, strength: Strength) -> Option<usize> {
        match self.stay {
            0 if strength > self.threshold => {
                self.stay = Self::STAY + 1;
                return None;
            }
            0 => {}
            _ => {
                self.stay -= 1;
                if self.stay > 0 {
                    return None;
                }
            }
        }
        self.at = if self.at + 1 < self.count { self.at + 1 } else { 0 };
        Some(self.at)
    }
}
