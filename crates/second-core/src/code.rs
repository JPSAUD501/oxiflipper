// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// The six digits that prove that the person holds both devices.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Code(u32);

impl Code {
    const ALL: u32 = 1_000_000;

    /// From 32 random bits. None for the few that would make some codes more likely than others: ask for new ones.
    pub const fn from_random(bits: u32) -> Option<Self> {
        if bits < u32::MAX / Self::ALL * Self::ALL { Some(Self(bits % Self::ALL)) } else { None }
    }

    /// The one that the radio made, for both sides to compare.
    pub(crate) const fn told(value: u32) -> Self {
        Self(value % Self::ALL)
    }

    pub const fn value(self) -> u32 {
        self.0
    }

    /// As the person reads them, with the zeros at the start.
    pub fn digits(self) -> [u8; 6] {
        let mut left = self.0;
        let mut digits = [0; 6];
        for digit in digits.iter_mut().rev() {
            *digit = (left % 10) as u8;
            left /= 10;
        }
        digits
    }
}

/// Never the digits, because this is what reaches a log.
impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Code(..)")
    }
}
