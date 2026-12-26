// SPDX-License-Identifier: GPL-3.0-only

/// A temperature in degrees Celsius that a machine can be set to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Degrees<const LEAST: u8, const MOST: u8>(u8);

impl<const LEAST: u8, const MOST: u8> Degrees<LEAST, MOST> {
    pub const LEAST: Self = Self(LEAST);
    pub const MOST: Self = Self(MOST);

    pub const fn new(degrees: u8) -> Option<Self> {
        if degrees >= LEAST && degrees <= MOST { Some(Self(degrees)) } else { None }
    }

    /// For one that is known as this is compiled.
    pub(crate) const fn known<const DEGREES: u8>() -> Self {
        const { assert!(DEGREES >= LEAST && DEGREES <= MOST) };
        Self(DEGREES)
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    /// One degree more, unless it is the most.
    pub fn warmer(self) -> Self {
        Self((self.0 + 1).min(MOST))
    }

    /// One degree less, unless it is the least.
    pub fn cooler(self) -> Self {
        Self((self.0 - 1).max(LEAST))
    }

    pub(crate) fn numbered(number: u32) -> Option<Self> {
        Self::new(u8::try_from(number).ok()?)
    }
}
