// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::{Both, Language};

/// A number with digits after the point, which is a comma in Portuguese: 12.4.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decimal {
    /// In the last of the digits.
    number: u32,
    digits: u32,
    language: Language,
}

impl Decimal {
    pub const POINT: Both = Both(".", ",");

    pub const fn new(number: u32, digits: u32, language: Language) -> Self {
        Self { number, digits, language }
    }

    /// Without the zeros at the end, for a number that somebody chose: 1.5, and 1. One that is measured keeps them, or
    /// its width would jump.
    pub const fn short(mut self) -> Self {
        while self.digits > 0 && self.number.is_multiple_of(10) {
            self.number /= 10;
            self.digits -= 1;
        }
        self
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let one = 10_u32.pow(self.digits);
        write!(formatter, "{}", self.number / one)?;
        if self.digits == 0 {
            return Ok(());
        }
        let (point, width) = (Self::POINT.of(self.language), self.digits as usize);
        write!(formatter, "{point}{:0width$}", self.number % one)
    }
}
