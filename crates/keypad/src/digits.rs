// SPDX-License-Identifier: GPL-3.0-only

//! An `f64` as decimal digits, and back. Both are exact, as in `core`. That one is faster, and takes 28 KB for it, which is
//! a fourth of all that an app may have.

use core::{cmp::Ordering, iter};

use oxiflipper_design::Line;

/// As many digits as an `f64` holds for sure.
pub const SURE: usize = 15;
/// With this many digits, no two numbers are written the same.
pub const EXACT: usize = 17;
/// Of four digits each. The middle between the two smallest numbers has 768 digits, and none has more.
const PARTS: usize = 194;
const TENS: u32 = 10_000;

/// All digits of a number. They come to an end, because ten can be halved.
struct Decimal {
    /// From the lowest one.
    parts: [u16; PARTS],
    length: usize,
    /// The power of ten of the lowest digit.
    power: i32,
}

impl Decimal {
    /// `bits` × 2^`twos`.
    fn new(bits: u64, twos: i32) -> Self {
        // A number with nothing after the point needs no power below zero.
        let spare = twos.min(0).unsigned_abs().min(bits.trailing_zeros());
        let (mut rest, twos) = (bits.unbounded_shr(spare), twos + spare as i32);
        let mut decimal = Self { parts: [0; PARTS], length: 0, power: twos.min(0) };
        while rest > 0 {
            decimal.push((rest % u64::from(TENS)) as u16);
            rest /= u64::from(TENS);
        }
        // Half of something is five times as much, a digit further down.
        let (factor, most) = if twos < 0 { (5_u32, 8) } else { (2, 16) };
        let mut left = twos.unsigned_abs();
        while left > 0 {
            let some = left.min(most);
            decimal.grow(factor.pow(some));
            left -= some;
        }
        decimal
    }

    fn push(&mut self, part: u16) {
        if let Some(place) = self.parts.get_mut(self.length) {
            *place = part;
            self.length += 1;
        }
    }

    fn used(&self) -> &[u16] {
        self.parts.get(..self.length).unwrap_or_default()
    }

    fn grow(&mut self, by: u32) {
        let mut more = 0;
        for part in self.parts.iter_mut().take(self.length) {
            let all = u32::from(*part) * by + more;
            *part = (all % TENS) as u16;
            more = all / TENS;
        }
        while more > 0 {
            self.push((more % TENS) as u16);
            more /= TENS;
        }
    }

    /// From the first one that is not zero.
    fn digits(&self) -> impl Iterator<Item = u8> {
        let of_part = |part: &u16| [part / 1_000, part / 100 % 10, part / 10 % 10, part % 10];
        self.used().iter().rev().flat_map(of_part).map(|digit| digit as u8).skip_while(|digit| *digit == 0)
    }

    /// The power of ten of the first digit.
    fn exponent(&self) -> i32 {
        self.power + self.digits().count() as i32 - 1
    }
}

/// The bits of a number that is not below zero, and the power of two of the lowest one.
fn split(number: u64) -> (u64, i32) {
    let fraction = number & ((1 << 52) - 1);
    match (number >> 52) as i32 {
        0 => (fraction, -1_074),
        exponent => (fraction | 1 << 52, exponent - 1_075),
    }
}

/// The first `count` digits of a number, rounded, and the power of ten of the first one. The sign is left out.
pub fn first_digits(value: f64, count: usize) -> ([u8; EXACT], i32) {
    let (bits, twos) = split(value.abs().to_bits());
    let mut first = [0; EXACT];
    if bits == 0 {
        return (first, 0);
    }
    let decimal = Decimal::new(bits, twos);
    let mut digits = decimal.digits();
    let count = count.min(EXACT);
    first.iter_mut().take(count).zip(&mut digits).for_each(|(to, digit)| *to = digit);
    // The middle goes to the even one.
    let is_odd = count.checked_sub(1).and_then(|last| first.get(last)).is_some_and(|last| last % 2 == 1);
    let is_up = match digits.next() {
        Some(5) => is_odd || digits.any(|digit| digit > 0),
        next => next > Some(5),
    };
    let mut exponent = decimal.exponent();
    if is_up {
        let mut carry = true;
        for digit in first.iter_mut().take(count).rev() {
            if !carry {
                break;
            }
            carry = *digit == 9;
            *digit = if carry { 0 } else { *digit + 1 };
        }
        if carry {
            first[0] = 1;
            exponent += 1;
        }
    }
    (first, exponent)
}

/// A number as text, with as many digits as it takes to read the same one back.
pub fn exact_text(value: f64) -> Line {
    let count = (SURE..EXACT).find(|count| rounded(value, *count) == value).unwrap_or(EXACT);
    let (digits, exponent) = first_digits(value, count);
    let mut text = Line::default();
    if value < 0.0 {
        text.push('-');
    }
    let count = digits.iter().rposition(|digit| *digit > 0).map_or(1, |last| last + 1);
    for (at, digit) in digits.iter().take(count).enumerate() {
        if at == 1 {
            text.push('.');
        }
        text.push(char::from(b'0' + digit));
    }
    // It cannot be full: this is far shorter than a line.
    let _ = core::fmt::Write::write_fmt(&mut text, format_args!("e{exponent}"));
    text
}

/// The number next to a value that has so many digits.
pub fn rounded(value: f64, count: usize) -> f64 {
    let (digits, exponent) = first_digits(value, count);
    let size = nearest(|| digits.into_iter().take(count), exponent, exponent - count as i32 + 1);
    size.copysign(value)
}

/// Reads the number that is next to what a text says: `12`, `.5`, `-1.5e-3`.
pub fn read_number(text: &str) -> Option<f64> {
    let (is_negative, size) = match text.strip_prefix('-') {
        Some(size) => (true, size),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (plain, power) = match size.split_once(['e', 'E']) {
        Some((plain, power)) => (plain, power_of(power)?),
        None => (size, 0),
    };
    let (whole, part) = plain.split_once('.').unwrap_or((plain, ""));
    let digits = || whole.bytes().chain(part.bytes()).map(|digit| digit.wrapping_sub(b'0'));
    if digits().next().is_none() || digits().any(|digit| digit > 9) {
        return None;
    }
    let value = nearest(digits, whole.len() as i32 - 1 + power, power - part.len() as i32);
    Some(if is_negative { -value } else { value })
}

fn power_of(text: &str) -> Option<i32> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    // Past every number, and still far from the last `i32`.
    let size = digits.bytes().fold(0, |power, digit| (power * 10 + i32::from(digit - b'0')).min(99_999));
    Some(sign * size)
}

/// The number next to these digits. `exponent` is the power of ten of the first one, and `lowest` that of the last one.
fn nearest<D: Iterator<Item = u8>>(digits: impl Fn() -> D, exponent: i32, lowest: i32) -> f64 {
    let zeros = digits().take_while(|digit| *digit == 0).count();
    let digits = || digits().skip(zeros);
    let exponent = exponent - zeros as i32;
    let count = digits().count();
    if count == 0 {
        return 0.0;
    }
    // Both of these are exact, so the one step that is left rounds the right way.
    if count <= SURE && lowest.abs() <= 22 {
        let all = digits().fold(0, |all: u64, digit| all * 10 + u64::from(digit)) as f64;
        let tens = (0..lowest.abs()).fold(1.0, |tens, _| tens * 10.0);
        return if lowest < 0 { all / tens } else { all * tens };
    }
    // The first number whose middle to the next one is not below the text. Their bits have the same order as they do.
    let (mut from, mut to) = (0, f64::INFINITY.to_bits());
    while from < to {
        let number = from.midpoint(to);
        let (bits, twos) = split(number);
        let order = match order(digits(), exponent, 2 * bits + 1, twos - 1) {
            // The middle goes to the even one.
            Ordering::Equal if number % 2 == 1 => Ordering::Greater,
            order => order,
        };
        if order.is_gt() { from = number + 1 } else { to = number }
    }
    f64::from_bits(from)
}

/// Compares these digits with `bits` × 2^`twos`.
fn order(digits: impl Iterator<Item = u8>, exponent: i32, bits: u64, twos: i32) -> Ordering {
    // The power of two times the logarithm of 2 is the power of ten, or one less. Most are far away, and end here.
    let near = ((bits.ilog2() as i32 + twos) * 78_913) >> 18;
    if !(near..=near + 1).contains(&exponent) {
        return exponent.cmp(&near);
    }
    let other = Decimal::new(bits, twos);
    let count = PARTS * 4;
    let digits = digits.chain(iter::repeat(0)).take(count);
    exponent.cmp(&other.exponent()).then_with(|| digits.cmp(other.digits().chain(iter::repeat(0)).take(count)))
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::format;
    use std::string::String;

    use proptest::prelude::*;

    use super::*;

    /// As `core` writes it.
    fn written((digits, exponent): ([u8; EXACT], i32), count: usize) -> String {
        let digits: String = digits[..count].iter().map(|digit| char::from(b'0' + digit)).collect();
        if count == 1 {
            format!("{digits}e{exponent}")
        } else {
            format!("{}.{}e{exponent}", &digits[..1], &digits[1..])
        }
    }

    #[test]
    fn a_text_is_the_number_next_to_it() {
        for text in [
            "0",
            "5.",
            ".5",
            "-0.1",
            "+2",
            "1e22",
            "1e23",
            "9007199254740993",
            "9007199254740992.99999999999999999999",
            "9007199254740993.00000000000000000001",
            "1.7976931348623157e308",
            "1.7976931348623159e308",
            "5e-324",
            "2.4703282292062327e-324",
            "2.4703282292062328e-324",
            "2.2250738585072011e-308",
            "1e400",
            "1e-400",
            "1e99999999999",
            "00000000000000000000000001",
            "0.00000000000000000000000000001",
            "0e5",
        ] {
            assert_eq!(read_number(text), text.parse().ok(), "{text}");
        }
        for text in ["", ".", "-", "e5", "1e", "1e+", "1.2.3", "1x", "inf"] {
            assert_eq!(read_number(text), None, "{text}");
        }
    }

    #[test]
    fn a_round_number_of_digits_ends_even() {
        for (value, count) in [(0.5, 1), (2.5, 1), (3.5, 1), (9.5, 1), (99.95, 3), (1e23, 17), (0.0, 3)] {
            assert_eq!(written(first_digits(value, count), count), format!("{value:.*e}", count - 1));
        }
        for value in [f64::MAX, f64::MIN_POSITIVE, 5e-324, 1.0, 0.1] {
            assert_eq!(written(first_digits(value, 17), 17), format!("{value:.16e}"));
        }
    }

    proptest! {
        #[test]
        fn any_number_has_the_digits_that_core_gives_it(value in proptest::num::f64::POSITIVE, count in 1..=EXACT) {
            prop_assert_eq!(written(first_digits(value, count), count), format!("{value:.*e}", count - 1));
        }

        #[test]
        fn any_number_is_the_same_when_it_is_read_back(value in proptest::num::f64::NORMAL | proptest::num::f64::SUBNORMAL) {
            prop_assert_eq!(read_number(exact_text(value).as_str()), Some(value));
        }

        #[test]
        fn any_digits_are_read_as_core_reads_them(text in "[0-9]{1,30}(\\.[0-9]{0,30})?(e[+-]?[0-9]{1,3})?") {
            prop_assert_eq!(read_number(&text), text.parse().ok());
        }
    }
}
