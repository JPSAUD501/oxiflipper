// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use core::fmt;
use core::str::FromStr;

use crate::Fault;

/// A number with a point, in millionths. Upstream writes six digits after the point, so none is lost.
///
/// It is not a float: reading one brings tables of 10 KB into the firmware, and 0.33 would not be 0.33.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug, Stays)]
pub struct Decimal(pub i64);

const ONE: i64 = 1_000_000;

impl FromStr for Decimal {
    type Err = Fault;

    fn from_str(word: &str) -> Result<Self, Fault> {
        let (is_negative, digits) = match word.as_bytes().first() {
            Some(b'-') => (true, &word[1..]),
            Some(b'+') => (false, &word[1..]),
            _ => (false, word),
        };
        let (whole, rest) = digits.split_once('.').unwrap_or((digits, ""));
        let mut all = whole.bytes().chain(rest.bytes());
        if (whole.is_empty() && rest.is_empty()) || !all.all(|digit| digit.is_ascii_digit()) {
            return Err(Fault::NotNumber);
        }
        let mut places = rest.bytes().chain(core::iter::repeat(b'0')).map(|digit| i64::from(digit - b'0'));
        let millionths = places.by_ref().take(6).fold(0, |number, digit| number * 10 + digit);
        let rounding = i64::from(places.next().is_some_and(|digit| digit >= 5));
        let whole = if whole.is_empty() { Some(0) } else { whole.parse::<i64>().ok() };
        let number = whole
            .and_then(|whole| whole.checked_mul(ONE)?.checked_add(millionths + rounding))
            .ok_or(Fault::OutOfRange)?;
        Ok(Self(if is_negative { -number } else { number }))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let number = self.0.unsigned_abs();
        write!(f, "{sign}{}.{:06}", number / ONE as u64, number % ONE as u64)
    }
}
