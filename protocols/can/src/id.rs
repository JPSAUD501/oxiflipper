// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_files::Fault;

/// Which message it is. There are short ones, of 11 bits, and long ones, of 29. The same number is another message in
/// each.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Id {
    number: u32,
    is_long: bool,
}

/// In a `.dbc` file, on a long one.
const LONG: u32 = 1 << 31;

impl Id {
    const LAST_SHORT: u32 = 0x7FF;
    const LAST: u32 = 0x1FFF_FFFF;

    /// None when no message has it.
    pub const fn long(number: u32) -> Option<Self> {
        if number <= Self::LAST { Some(Self { number, is_long: true }) } else { None }
    }

    /// The short one when there is one with this number.
    pub const fn of(number: u32) -> Option<Self> {
        if number <= Self::LAST_SHORT { Some(Self { number, is_long: false }) } else { Self::long(number) }
    }

    /// With `0x` or without. As in a log, one with all of its 8 digits is a long one, however small it is.
    pub fn from_hex(text: &str) -> Result<Self, Fault> {
        let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
        if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return Err(Fault::NotHex);
        }
        let number = u32::from_str_radix(digits, 16).map_err(|_| Fault::OutOfRange)?;
        if digits.len() == 8 { Self::long(number) } else { Self::of(number) }.ok_or(Fault::OutOfRange)
    }

    /// As it is in a `.dbc` file, or the plain number.
    pub fn from_dbc(text: &str) -> Result<Self, Fault> {
        if text.is_empty() || !text.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(Fault::NotNumber);
        }
        let number: u32 = text.parse().map_err(|_| Fault::OutOfRange)?;
        if number & LONG == 0 { Self::of(number) } else { Self::long(number & !LONG) }.ok_or(Fault::OutOfRange)
    }

    /// The number of the message in a `.dbc` file.
    pub const fn dbc(self) -> u32 {
        if self.is_long { self.number | LONG } else { self.number }
    }
}

/// As [`Id::from_hex`] reads it again, and Momentum's app does.
impl fmt::Display for Id {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_long { write!(to, "0x{:08X}", self.number) } else { write!(to, "0x{:03X}", self.number) }
    }
}
