// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write as _;

use oxiflipper_design::{Line, Weight};

use crate::signs::width;

/// As many digits as an `f64` holds for sure. What comes after them is made up, and is why some calculators say that
/// 0.1 + 0.2 is 0.30000000000000004.
const DIGITS: usize = 15;
/// With this many, no two numbers are written the same.
const EXACT: usize = 17;
/// From here on zeros after the point are harder to count than an exponent is to read.
const LEAST_EXPONENT: i32 = -7;

/// A number as it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Number {
    is_negative: bool,
    digits: [u8; DIGITS],
    /// Without the zeros at the end. There are none in zero.
    count: usize,
    /// Of the first digit: 2 for 123.
    exponent: i32,
    /// There is more after these digits, as in a third.
    goes_on: bool,
}

impl Number {
    /// None for what is no number.
    pub fn new(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        let near = Self::cut(value, DIGITS)?;
        // Digits up to the last one, and still not the same number.
        let goes_on = near.count == DIGITS && tidy(value) != value;
        if goes_on { Some(Self { goes_on, ..Self::cut(value, EXACT)? }) } else { Some(near) }
    }

    /// `whole` × 10^`power`. An app that needs no more than this leaves out all that reads and writes an `f64`, which is
    /// more than half of what it would weigh.
    pub fn of_whole(whole: u32, power: i32) -> Self {
        let text = Line::from_format(format_args!("{whole}"));
        let mut digits = [0; DIGITS];
        digits.iter_mut().zip(text.as_str().bytes()).for_each(|(to, from)| *to = from);
        let count = text.as_str().trim_end_matches('0').len();
        let exponent = if count == 0 { 0 } else { text.as_str().len() as i32 - 1 + power };
        Self { is_negative: false, digits, count, exponent, goes_on: false }
    }

    /// The first digits of a number that is rounded to this many.
    fn cut(value: f64, rounded: usize) -> Option<Self> {
        let text = Line::from_format(format_args!("{:.*e}", rounded - 1, value.abs()));
        let (mantissa, exponent) = text.as_str().split_once('e')?;
        let mut digits = [0; DIGITS];
        digits.iter_mut().zip(mantissa.bytes().filter(u8::is_ascii_digit)).for_each(|(to, from)| *to = from);
        let count = digits.iter().rposition(|digit| *digit != b'0').map_or(0, |last| last + 1);
        let is_negative = value < 0.0 && count > 0;
        Some(Self { is_negative, digits, count, exponent: exponent.parse().ok()?, goes_on: false })
    }

    /// With at most this many digits. What is left out is after "…", and not rounded: 2 / 3 is 0.666… and not 0.667….
    /// A number that is too large or too small for that has an exponent: 1.5e20.
    pub fn text(&self, most: usize) -> Line {
        let mut text = Line::default();
        if self.is_negative {
            text.push('-');
        }
        if self.count == 0 {
            text.push('0');
            return text;
        }
        let shown = self.count.min(most.max(1));
        let more = if shown < self.count || self.goes_on { "…" } else { "" };
        let digit = |at: usize| char::from(if at < shown { self.digits[at] } else { b'0' });
        let is_plain = match usize::try_from(self.exponent) {
            // A digit before the point is never left out.
            Ok(exponent) => exponent < if more.is_empty() { DIGITS } else { shown },
            Err(_) => self.exponent >= LEAST_EXPONENT,
        };
        // Before the point.
        let whole = if is_plain { self.exponent + 1 } else { 1 };
        if whole <= 0 {
            text.push('0');
        }
        for at in 0..usize::try_from(whole).unwrap_or(0) {
            text.push(digit(at));
        }
        let first = usize::try_from(whole).unwrap_or(0);
        if first < shown {
            text.push('.');
            (whole..0).for_each(|_| _ = text.push('0'));
            (first..shown).for_each(|at| _ = text.push(digit(at)));
        }
        // It cannot be full: this is far shorter than a line.
        let _ = text.write_str(more);
        if !is_plain {
            let _ = write!(text, "e{}", self.exponent);
        }
        text
    }

    /// All that there may be of a number.
    pub const ALL: usize = DIGITS;

    /// With at most this many digits, and no more than there is room for, in dots.
    pub fn fitted(&self, most: usize, room: i32, weight: Weight) -> Line {
        self.longest(most, |text| width(text, weight) <= room)
    }

    /// With at most this many digits, and no more than what `fits` takes.
    pub fn longest(&self, most: usize, fits: impl Fn(&str) -> bool) -> Line {
        let mut texts = (1..=most).rev().map(|most| self.text(most));
        texts.find(|text| fits(text.as_str())).unwrap_or_else(|| self.text(1))
    }

    /// The same number for a unit with a prefix: 4700 is 4.7 with a "k". `prefixes` are for each thousand from
    /// `1000^first` on, from small to large.
    pub fn scaled(self, prefixes: &[&'static str], first: i32) -> (Self, &'static str) {
        let last = prefixes.len() as i32 - 1;
        let thousands = if self.count == 0 { 0 } else { self.exponent.div_euclid(3) }.clamp(first, first + last);
        let prefix = usize::try_from(thousands - first).ok().and_then(|at| prefixes.get(at)).copied();
        (Self { exponent: self.exponent - 3 * thousands, ..self }, prefix.unwrap_or_default())
    }
}

/// A number on two lines at most, and none on the second one while there is room on the first. It goes on after any of
/// its signs. A break between words would leave a "-" alone, and take all of the digits to the next line.
pub fn halves(text: &str, room: i32, weight: Weight) -> [&str; 2] {
    let ends = text.char_indices().map(|(at, _)| at).chain([text.len()]);
    let end = ends.take_while(|end| width(&text[..*end], weight) <= room).last().unwrap_or(0);
    let (first, rest) = text.split_at(end);
    [first, rest]
}

/// The nearest number with no more digits than a person sees, so that 434.99999999999994 is 435.
pub fn tidy(value: f64) -> f64 {
    let text = Line::from_format(format_args!("{:.*e}", DIGITS - 1, value));
    text.as_str().parse().unwrap_or(value)
}

/// Whole numbers have no last digit that a computer made up.
pub fn are_whole(numbers: [f64; 2]) -> bool {
    numbers.iter().all(|number| number % 1.0 == 0.0)
}

/// 0.1 + 0.2 − 0.3 is what is left of the last digit of each, and that is nothing.
pub fn sum(a: f64, b: f64) -> f64 {
    let sum = a + b;
    if sum.abs() < 5e-16 * a.abs().max(b.abs()) && !are_whole([a, b]) { 0.0 } else { sum }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn is(value: f64, most: usize, text: &str) {
        assert_eq!(Number::new(value).expect("a number").text(most).as_str(), text);
    }

    #[test]
    fn a_number_says_when_it_goes_on() {
        is(0.0, 10, "0");
        is(-0.0, 10, "0");
        is(1.05, 10, "1.05");
        is(-0.5, 10, "-0.5");
        is(0.1 + 0.2, 15, "0.3");
        is(1.0 / 3.0, 5, "0.33333…");
        is(2.0 / 3.0, 5, "0.66666…");
        is(2.0 / 3.0, 15, "0.666666666666666…");
        is(0.123_456_789_012_345, 15, "0.123456789012345");
        is(123_456.0, 6, "123456");
        is(1_000_000.0, 3, "1000000");
        is(123_456.0, 5, "1.2345…e5");
        is(123_456.7, 6, "123456…");
        is(999_999_999_999_999.0, 15, "999999999999999");
        is(1e15, 15, "1e15");
        is(1.5e20, 15, "1.5e20");
        is(0.000_000_125, 5, "0.000000125");
        is(0.000_000_012_5, 5, "1.25e-8");
        is(f64::MAX, 4, "1.797…e308");
        is(f64::MIN_POSITIVE, 4, "2.225…e-308");
        is(5e-324, 15, "4.94065645841247e-324");
        assert_eq!([f64::NAN, f64::INFINITY, f64::NEG_INFINITY].map(Number::new), [None; 3]);
    }

    #[test]
    fn a_whole_number_and_a_power_of_ten_are_the_same_number() {
        for (whole, power, value) in [
            (0, 9, 0.0),
            (47, 2, 4700.0),
            (22, -1, 2.2),
            (100, -2, 1.0),
            (999, 9, 999e9),
            (u32::MAX, 0, 4_294_967_295.0),
        ] {
            assert_eq!(Number::of_whole(whole, power).text(15), Number::new(value).expect("a number").text(15));
        }
    }

    #[test]
    fn a_prefix_takes_thousands() {
        let scaled = |value: f64| {
            let (number, prefix) = Number::new(value).expect("a number").scaled(&["u", "m", "", "k", "M"], -2);
            Line::from_format(format_args!("{} {prefix}", number.text(15).as_str()))
        };
        for (value, text) in [
            (0.0, "0 "),
            (4700.0, "4.7 k"),
            (999.0, "999 "),
            (1000.0, "1 k"),
            (0.02, "20 m"),
            (-0.000_002_5, "-2.5 u"),
            (0.000_000_002_5, "0.0025 u"),
            (2.5e9, "2500 M"),
        ] {
            assert_eq!(scaled(value).as_str(), text);
        }
    }

    #[test]
    fn what_a_computer_adds_at_the_end_goes_away() {
        assert_eq!([4.35 * 100.0, 0.1 + 0.2, 1e300].map(tidy), [435.0, 0.3, 1e300]);
        assert_eq!([sum(0.1 + 0.2, -0.3), sum(9_007_199_254_740_991.0, -9_007_199_254_740_990.0)], [0.0, 1.0]);
    }
}
