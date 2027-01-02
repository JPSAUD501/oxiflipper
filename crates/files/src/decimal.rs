// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Write};
use core::str::FromStr;
use oxiflipper_stays::Stays;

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
        let (is_negative, digits) = match word.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, word.strip_prefix('+').unwrap_or(word)),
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
        self.write(f)
    }
}

impl Decimal {
    pub(crate) fn write(self, out: &mut dyn Write) -> fmt::Result {
        digits(self.0.unsigned_abs(), self.0 < 0, PLACES, out)
    }
}

/// Writes a number that has a point before the last few of its digits, or has none.
pub(crate) fn digits(mut left: u64, is_negative: bool, places: usize, out: &mut dyn Write) -> fmt::Result {
    if is_negative {
        out.write_str("-")?;
    }
    let mut has_begun = false;
    for (power, after) in POWERS.into_iter().zip((0..POWERS.len()).rev()) {
        let mut digit = b'0';
        while left >= power {
            (left, digit) = (left - power, digit + 1);
        }
        // The last one before the point is there also when it is 0.
        has_begun |= digit != b'0' || after == places;
        if after + 1 == places {
            out.write_str(".")?;
        }
        if has_begun {
            out.write_char(char::from(digit))?;
        }
    }
    Ok(())
}

/// How many digits are after the point.
const PLACES: usize = 6;

/// What each digit counts, from the first that a number can have. With these it takes no division of 64 bits, which is a
/// kilobyte in the program of an app that has no other use for it.
const POWERS: [u64; 19] = {
    let mut powers = [1; 19];
    let mut at = powers.len() - 1;
    while at > 0 {
        powers[at - 1] = 10 * powers[at];
        at -= 1;
    }
    powers
};
