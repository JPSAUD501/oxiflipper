// SPDX-License-Identifier: GPL-3.0-only

use core::{cmp::Ordering, fmt, str::FromStr};

use oxiflipper_files::Fault;

/// How many digits a number can have, and how many of them after the point.
const MOST: u8 = 18;
const ONE: i64 = 10_i64.pow(MOST as u32);

/// A number that a person gave, digit by digit. A float would make another one of 0.1, and the
/// [`Decimal`](oxiflipper_files::Decimal) of the other files has six places, where 1/256 needs eight.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Number {
    /// Without zeros at the end, when there are places. So two that are the same look the same. As bytes they need no gap
    /// behind the places, and an app keeps hundreds of them.
    digits: [u8; 8],
    places: u8,
}

/// What a signal says, with all of its digits.
#[derive(Clone, Copy, Debug)]
pub struct Amount {
    digits: i128,
    places: u8,
}

impl Number {
    pub const ZERO: Self = Self::new(0, 0);
    pub const ONE: Self = Self::new(1, 0);

    const fn new(digits: i64, places: u8) -> Self {
        Self { digits: digits.to_le_bytes(), places }
    }

    const fn digits(self) -> i64 {
        i64::from_le_bytes(self.digits)
    }

    /// The digits with this many places, rounded.
    const fn at(self, places: u8) -> i128 {
        let digits = self.digits() as i128;
        if places >= self.places {
            digits * power(places - self.places)
        } else {
            rounded(digits, power(self.places - places))
        }
    }
}

impl From<Number> for Amount {
    fn from(number: Number) -> Self {
        Self { digits: number.digits().into(), places: number.places }
    }
}

impl Amount {
    /// `whole * factor + offset`. A whole number of 64 bits and a factor always fit.
    pub(crate) fn new(whole: i128, factor: Number, offset: Number) -> Self {
        let product = whole * i128::from(factor.digits());
        let places = factor.places.max(offset.places);
        let exact = product
            .checked_mul(power(places - factor.places))
            .and_then(|product| product.checked_add(offset.at(places)))
            .map(|digits| Self { digits, places });
        // Without room for all places the number is so large that nobody misses the last ones of the offset.
        exact
            .unwrap_or_else(|| Self { digits: product.saturating_add(offset.at(factor.places)), places: factor.places })
    }

    /// The whole number under it, and the rest in the smallest places that there are.
    const fn parts(self) -> (i128, i128) {
        let one = power(self.places);
        (self.digits.div_euclid(one), self.digits.rem_euclid(one) * power(MOST - self.places))
    }

    /// With at most this many places.
    pub const fn rounded(self, places: u8) -> Self {
        if places >= self.places {
            return self;
        }
        Self { digits: rounded(self.digits, power(self.places - places)), places }
    }
}

const fn power(places: u8) -> i128 {
    10_i128.pow(places as u32)
}

/// A half goes away from zero.
const fn rounded(digits: i128, by: i128) -> i128 {
    let (whole, rest) = (digits / by, digits % by);
    if 2 * rest.abs() >= by { whole + digits.signum() } else { whole }
}

impl PartialEq for Amount {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Amount {}

impl PartialOrd for Amount {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Amount {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts().cmp(&other.parts())
    }
}

/// `-40.5`, and also `1e-7`. A `_` is a point too, because Momentum's keyboard has no point.
impl FromStr for Number {
    type Err = Fault;

    fn from_str(text: &str) -> Result<Self, Fault> {
        let (is_negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (plain, exponent) = match rest.split_once(['e', 'E']) {
            Some((plain, exponent)) => (plain, exponent.parse::<i32>().map_err(|_| Fault::NotNumber)?),
            None => (rest, 0),
        };
        let (whole, part) = plain.split_once(['.', '_']).unwrap_or((plain, ""));
        let mut all = whole.bytes().chain(part.bytes());
        if (whole.is_empty() && part.is_empty()) || !all.all(|digit| digit.is_ascii_digit()) {
            return Err(Fault::NotNumber);
        }
        if whole.bytes().chain(part.bytes()).all(|digit| digit == b'0') {
            return Ok(Self::ZERO);
        }

        let is_full = |digits: i64| digits >= ONE / 10;
        let mut digits: i64 = 0;
        for digit in whole.bytes() {
            if is_full(digits) {
                return Err(Fault::OutOfRange);
            }
            digits = digits * 10 + i64::from(digit - b'0');
        }
        let mut places: i32 = 0;
        for digit in part.bytes() {
            // What has no room any more only rounds the last one that has.
            if is_full(digits) {
                digits += i64::from(digit >= b'5');
                break;
            }
            digits = digits * 10 + i64::from(digit - b'0');
            places += 1;
        }

        places = places.saturating_sub(exponent);
        let most = i32::from(MOST);
        if places > most {
            let less = u8::try_from(places - most).ok().filter(|less| *less <= MOST).ok_or(Fault::OutOfRange)?;
            digits = rounded(digits.into(), power(less)) as i64;
            places = most;
        }
        if places < 0 {
            let more = 10_i64.checked_pow(places.unsigned_abs()).and_then(|power| digits.checked_mul(power));
            digits = more.ok_or(Fault::OutOfRange)?;
            places = 0;
        }
        while places > 0 && digits % 10 == 0 && digits != 0 {
            digits /= 10;
            places -= 1;
        }
        // One that is too small to have any digits left would be a zero that nobody asked for.
        if digits == 0 || digits >= ONE {
            return Err(Fault::OutOfRange);
        }
        Ok(Self::new(if is_negative { -digits } else { digits }, places as u8))
    }
}

impl fmt::Display for Number {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        Amount::from(*self).fmt(to)
    }
}

/// Without the zeros that say nothing: `204.5`.
impl fmt::Display for Amount {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The largest one has 39 digits, and all of them are zeros in front of a small one.
        let mut letters = [b'0'; 39];
        let mut rest = self.digits.unsigned_abs();
        for letter in letters.iter_mut().rev() {
            *letter += (rest % 10) as u8;
            rest /= 10;
        }
        let (whole, part) = letters.split_at(letters.len() - usize::from(self.places));
        let zeros = whole.iter().take(whole.len() - 1).take_while(|letter| **letter == b'0').count();
        let kept = part.iter().rposition(|letter| *letter != b'0').map_or(0, |last| last + 1);
        let sign: &[u8] = if self.digits < 0 { b"-" } else { b"" };
        let point: &[u8] = if kept > 0 { b"." } else { b"" };
        let mut texts = [sign, &whole[zeros..], point, &part[..kept]].into_iter().map(str::from_utf8);
        texts.try_for_each(|text| to.write_str(text.unwrap_or_default()))
    }
}
