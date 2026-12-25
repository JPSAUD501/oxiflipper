// SPDX-License-Identifier: GPL-3.0-only

//! Numbers and their text. `core` can do both, and takes more flash for it than the whole machine.

/// A number with 64 bits of precision, `bits` * 2^`power`, for the way between two and ten. The lowest bit is also set when
/// something below it was lost, so that rounding to an `f64` after one step is exact.
#[derive(Clone, Copy)]
struct Wide {
    /// The highest bit is set.
    bits: u64,
    power: i32,
}

/// 5^27 is the last one that 64 bits hold.
const MOST_FIVES: i32 = 27;

impl Wide {
    /// Not of zero.
    fn new(bits: u64, power: i32) -> Self {
        let up = bits.leading_zeros();
        Self { bits: bits << up, power: power - up as i32 }
    }

    fn times(self, other: Self) -> Self {
        let product = self.bits as u128 * other.bits as u128;
        let (high, low) = ((product >> 64) as u64, product as u64);
        let power = self.power + other.power + 64;
        if high >> 63 == 1 {
            Self { bits: high | (low != 0) as u64, power }
        } else {
            Self { bits: high << 1 | low >> 63 | (low << 1 != 0) as u64, power: power - 1 }
        }
    }

    fn over(self, other: Self) -> Self {
        let (mut bits, mut rest, mut is_over) = (0u64, self.bits, false);
        let mut power = self.power - other.power + 1;
        while bits >> 63 == 0 {
            let fits = is_over || rest >= other.bits;
            if fits {
                rest = rest.wrapping_sub(other.bits);
            }
            bits = bits << 1 | fits as u64;
            is_over = rest >> 63 == 1;
            rest <<= 1;
            power -= 1;
        }
        Self { bits: bits | (is_over || rest != 0) as u64, power }
    }

    /// Times ten to a power.
    fn scale(mut self, mut tens: i32) -> Self {
        while tens != 0 {
            let step = tens.clamp(-MOST_FIVES, MOST_FIVES);
            let fives = Self::new(5u64.pow(step.unsigned_abs()), 0);
            self = if step > 0 { self.times(fives) } else { self.over(fives) };
            self.power += step;
            tens -= step;
        }
        self
    }

    fn to_f64(self) -> f64 {
        // The power of the lowest of 53 bits. Below the smallest one, fewer bits are left.
        let power = (self.power + 11).max(-1074);
        let down = (power - self.power) as u32;
        if down > 64 {
            return 0.0;
        }
        let half = 1u64 << (down - 1);
        let kept = if down == 64 { 0 } else { self.bits >> down };
        let rest = if down == 64 { self.bits } else { self.bits & ((1 << down) - 1) };
        let kept = kept + (rest > half || rest == half && kept & 1 == 1) as u64;
        if power + 1074 >= 2046 {
            return f64::INFINITY;
        }
        // A carry out of the 53 bits ends in the exponent, where it belongs.
        let exponent = (power + 1074) as u64;
        f64::from_bits((exponent << 52) + kept)
    }
}

/// Reads a number as a script writes it: `12`, `0x1F`, `1.5e-3`.
pub(crate) fn parse(text: &[u8]) -> Option<f64> {
    if let [b'0', b'x' | b'X', digits @ ..] = text {
        let mut value = 0.0;
        for &digit in digits {
            value = value * 16.0 + (digit as char).to_digit(16)? as f64;
        }
        return Some(value);
    }
    let mut digits = 0u64;
    let mut tens = 0i32;
    let mut seen_point = false;
    let mut rest = text;
    while let [byte, after @ ..] = rest {
        match byte {
            b'0'..=b'9' => {
                // What is beyond 19 digits only moves the point.
                let fits = digits < u64::MAX / 10 - 1;
                if fits {
                    digits = digits * 10 + (byte - b'0') as u64;
                }
                tens += !fits as i32 - seen_point as i32;
            }
            b'.' if !seen_point => seen_point = true,
            _ => break,
        }
        rest = after;
    }
    if let [b'e' | b'E', after @ ..] = rest {
        let (down, after) = match after {
            [b'-', after @ ..] => (true, after),
            [b'+', after @ ..] => (false, after),
            _ => (false, after),
        };
        let mut power = 0i32;
        for byte in after {
            let digit = byte.checked_sub(b'0').filter(|digit| *digit < 10)?;
            power = (power * 10 + digit as i32).min(9999);
        }
        if after.is_empty() {
            return None;
        }
        tens += if down { -power } else { power };
        rest = &[];
    }
    if !rest.is_empty() {
        return None;
    }
    if digits == 0 || tens < -400 {
        return Some(0.0);
    }
    Some(Wide::new(digits, 0).scale(tens.min(400)).to_f64())
}

/// The text of a number.
pub(crate) struct Digits {
    bytes: [u8; 68],
    /// Where the text starts: it is written from its end.
    start: usize,
}

impl Digits {
    fn new() -> Self {
        Self { bytes: [0; 68], start: 68 }
    }

    pub fn text(&self) -> &[u8] {
        self.bytes.get(self.start..).unwrap_or_default()
    }

    fn put(&mut self, byte: u8) {
        self.start = self.start.saturating_sub(1);
        if let Some(place) = self.bytes.get_mut(self.start) {
            *place = byte;
        }
    }

    /// The number, with zeros in front up to `least` digits.
    fn put_number(&mut self, mut number: u64, base: u32, mut least: u32) {
        let base = base.max(2) as u64;
        while number > 0 || least > 0 {
            let digit = (number % base) as u8;
            self.put(if digit < 10 { b'0' + digit } else { b'a' + digit - 10 });
            number /= base;
            least = least.saturating_sub(1);
        }
    }

    /// A whole number in a base from 2 to 36.
    pub fn whole(number: i64, base: u32) -> Self {
        let mut digits = Self::new();
        digits.put_number(number.unsigned_abs(), base, 1);
        if number < 0 {
            digits.put(b'-');
        }
        digits
    }

    /// As Momentum shows a number: whole, or with six digits after the point.
    pub fn shown(number: f64) -> Self {
        Self::decimal(number, false)
    }

    /// As `toString` gives it: 15 digits from the first one that is not a zero, without the zeros at the end.
    pub fn exact(number: f64) -> Self {
        Self::decimal(number, true)
    }

    fn decimal(number: f64, is_exact: bool) -> Self {
        let mut digits = Self::new();
        let size = number.abs();
        if number.is_nan() {
            digits.put_text(b"nan");
            return digits;
        }
        if size < 9.2e18 && size as u64 as f64 == size {
            return Self::whole(number as i64, 10);
        }
        if size == f64::INFINITY {
            digits.put_text(b"inf");
        } else if size >= 9.2e18 || is_exact && size < 1e-4 {
            let places = if is_exact { 14 } else { 6 };
            let (mut one_to_ten, mut tens) = scientific(size);
            if one_to_ten + 0.5 / ten_to(places) >= 10.0 {
                one_to_ten = 1.0;
                tens += 1;
            }
            digits.put_number(tens.unsigned_abs() as u64, 10, 2);
            digits.put(if tens < 0 { b'-' } else { b'+' });
            digits.put(b'e');
            digits.put_fraction(one_to_ten, places, is_exact);
        } else {
            let mut places = if is_exact { 18 } else { 6 };
            while is_exact && places > 0 && size * ten_to(places) >= 1e15 {
                places -= 1;
            }
            digits.put_fraction(size, places, is_exact);
        }
        if number < 0.0 {
            digits.put(b'-');
        }
        digits
    }

    fn put_text(&mut self, text: &[u8]) {
        for &byte in text.iter().rev() {
            self.put(byte);
        }
    }

    /// Rounds like the printf of the Flipper: up from the middle, and from the middle to an even digit, but never to 0.
    fn put_fraction(&mut self, number: f64, mut places: u32, trim: bool) {
        let one = ten_to(places);
        let mut whole = number as u64;
        let scaled = (number - whole as f64) * one;
        let mut part = scaled as u64;
        let rest = scaled - part as f64;
        if rest > 0.5 || rest == 0.5 && (part == 0 || part & 1 == 1) {
            part += 1;
            if part as f64 >= one {
                part = 0;
                whole += 1;
            }
        }
        while trim && places > 0 && part.is_multiple_of(10) {
            part /= 10;
            places -= 1;
        }
        if places > 0 {
            self.put_number(part, 10, places);
            self.put(b'.');
        }
        self.put_number(whole, 10, 1);
    }
}

/// Exact up to 22.
fn ten_to(power: u32) -> f64 {
    (0..power).fold(1.0, |ten, _| ten * 10.0)
}

/// A number from 1 to 10, and how many tens it takes to the one given. Not of zero.
fn scientific(number: f64) -> (f64, i32) {
    let bits = number.to_bits();
    let exponent = (bits >> 52) as i32 & 0x7ff;
    let fraction = bits & ((1 << 52) - 1);
    let wide = match exponent {
        0 => Wide::new(fraction, -1074),
        _ => Wide::new(fraction | 1 << 52, exponent - 1075),
    };
    // The power of two times the logarithm of 2 is the power of ten, or one less.
    let tens = ((wide.power + 63) * 78913) >> 18;
    let one_to_ten = wide.scale(-tens).to_f64();
    if one_to_ten < 10.0 { (one_to_ten, tens) } else { (wide.scale(-tens - 1).to_f64(), tens + 1) }
}

/// `parseInt`: a text with a number in a base, as Momentum reads it. For base 0 the text says it, as in `0x1f`, `0b11` or
/// `017`. What is no number is 0.
pub(crate) fn parse_int(text: &[u8], mut base: u32) -> i32 {
    let space = text.iter().take_while(|byte| matches!(byte, b'\t'..=b'\r' | b' ')).count();
    let mut text = text.get(space..).unwrap_or_default();
    let negative = text.first() == Some(&b'-');
    if let [b'-' | b'+', rest @ ..] = text {
        text = rest;
    }
    let said = match text {
        [b'0', b'x' | b'X', rest @ ..] => {
            text = rest;
            16
        }
        [b'0', b'b' | b'B', rest @ ..] => {
            text = rest;
            2
        }
        [b'0', ..] => 8,
        _ => 10,
    };
    if base == 0 {
        base = said;
    }
    let limit = i32::MAX as u64 + negative as u64;
    let mut number = 0u64;
    for &byte in text {
        let Some(digit) = (byte as char).to_digit(36).filter(|digit| *digit < base) else { break };
        number = number * base as u64 + digit as u64;
        if number > limit {
            return 0;
        }
    }
    if negative { (number as i64).wrapping_neg() as i32 } else { number as i32 }
}

#[cfg(test)]
mod tests {
    use std::format;
    use std::string::String;

    use super::*;
    use proptest::prelude::*;

    fn text(digits: Digits) -> String {
        String::from_utf8_lossy(digits.text()).into_owned()
    }

    #[test]
    fn numbers_are_read_like_the_standard_library_reads_them() {
        for number in [
            "0",
            "1",
            "0.1",
            "0.125",
            "2.5",
            "1e22",
            "1e23",
            "9007199254740993",
            "123456789.123456789",
            "1e308",
            "1.7976931348623157e308",
            "1.7976931348623159e308",
            "5e-324",
            "2e-324",
            "2.2250738585072014e-308",
            "2.225073858507201e-308",
            "12345678901234567890",
            "1e400",
            "1e-400",
            "0.000001",
            "179769313486231570000",
        ] {
            assert_eq!(parse(number.as_bytes()), number.parse::<f64>().ok(), "{number}");
        }
        assert_eq!(parse(b"0xFFFFFFFFFF"), Some(1_099_511_627_775.0));
        assert_eq!(parse(b"5."), Some(5.0));
        for broken in ["1e", "1e+", "0x1g", "1.toString", "12ab", "1e5.2"] {
            assert_eq!(parse(broken.as_bytes()), None, "{broken}");
        }
    }

    #[test]
    fn numbers_at_their_limits_have_a_text() {
        assert_eq!(text(Digits::shown(1e18)), "1000000000000000000");
        assert_eq!(text(Digits::shown(-1e300)), "-1.000000e+300");
        assert_eq!(text(Digits::shown(f64::NEG_INFINITY)), "-inf");
        assert_eq!(text(Digits::exact(1e-10)), "1e-10");
        assert_eq!(text(Digits::exact(1234567.5)), "1234567.5");
        assert_eq!(text(Digits::exact(1e21)), "1e+21");
        assert_eq!(text(Digits::exact(9.999999999999999e-5)), "1e-04");
        assert_eq!(text(Digits::exact(1e23)), "1e+23");
        assert_eq!(text(Digits::whole(i64::MIN, 2)).len(), 65);
    }

    #[test]
    fn a_power_of_two_shows_how_many_tens_it_has() {
        for power in -1074..1024 {
            let number = 2f64.powf(power as f64);
            let (one_to_ten, tens) = scientific(number);
            let shown = format!("{number:.17e}");
            assert!((1.0..10.0).contains(&one_to_ten), "2^{power} is {one_to_ten} and {tens} tens");
            assert_eq!(shown.split_once('e').map(|parts| parts.1), Some(format!("{tens}").as_str()), "2^{power}");
        }
    }

    proptest! {
        #[test]
        fn a_number_with_up_to_17_digits_is_read_right(digits in 1u64..100_000_000_000_000_000, tens in -30i32..30) {
            let text = format!("{digits}e{tens}");
            prop_assert_eq!(parse(text.as_bytes()), text.parse::<f64>().ok());
        }

        #[test]
        fn any_number_is_read_close_to_right(number in proptest::num::f64::NORMAL) {
            let text = format!("{:e}", number.abs());
            let read = parse(text.as_bytes()).unwrap_or(0.0);
            prop_assert!(read.to_bits().abs_diff(number.abs().to_bits()) <= 1, "{} is not {}", read, number);
        }

        #[test]
        fn a_fraction_is_shown_like_printf_shows_it(number in -1e6f64..1e6) {
            // A tie is the one place where the printf of the Flipper differs, and a random number has none.
            prop_assert_eq!(text(Digits::shown(number)), format!("{number:.6}"));
        }

        #[test]
        fn an_exact_text_is_read_back_as_the_same_number(digits in 1i64..1_000_000_000_000_000, tens in -40i32..40) {
            let number: f64 = format!("{digits}e{tens}").parse().expect("a number");
            let shown = text(Digits::exact(number));
            prop_assert_eq!(parse(shown.as_bytes()), Some(number), "{}", shown);
        }
    }
}
