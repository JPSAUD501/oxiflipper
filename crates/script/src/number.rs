// SPDX-License-Identifier: GPL-3.0-only

//! Numbers and their text. `core` can do both, and takes more flash for it than the whole machine.

/// The digits of a number that say which `f64` it is. The exact middle between two of them has no more than 767, so what
/// comes after these can only say that it is past the middle.
const MOST_DIGITS: usize = 768;
/// 16 bits each. The largest is the number with the most digits, once it has room for [`Big::times`].
const PARTS: usize = 168;
/// 5^6 is the last one that 16 bits hold.
const FIVES: u32 = 6;

/// A whole number that is as large as it has to be, for the way between two and ten. An `f64` that is rounded once from it
/// is the right one, however many tens are in between.
struct Big {
    /// From the lowest one. Those above `length` are 0, and the one below it is not.
    parts: [u16; PARTS],
    length: usize,
    /// Something below the lowest bit was lost.
    is_more: bool,
}

impl Big {
    fn new(mut number: u64) -> Self {
        let mut big = Self { parts: [0; PARTS], length: 0, is_more: false };
        while number > 0 {
            big.push(number as u16);
            number >>= 16;
        }
        big
    }

    fn push(&mut self, part: u16) {
        if let Some(place) = self.parts.get_mut(self.length) {
            *place = part;
            self.length += 1;
        }
    }

    fn used(&mut self) -> &mut [u16] {
        self.parts.get_mut(..self.length).unwrap_or_default()
    }

    /// Times one number, and another one added.
    fn grow(&mut self, by: u16, mut more: u16) {
        for part in self.used() {
            let all = *part as u32 * by as u32 + more as u32;
            *part = all as u16;
            more = (all >> 16) as u16;
        }
        if more > 0 {
            self.push(more);
        }
    }

    fn shrink(&mut self, by: u16) {
        let mut rest = 0;
        for part in self.used().iter_mut().rev() {
            let all = rest << 16 | *part as u32;
            *part = (all / by as u32) as u16;
            rest = all % by as u32;
        }
        self.is_more |= rest > 0;
        while self.used().last() == Some(&0) {
            self.length -= 1;
        }
    }

    /// The `f64` next to this number times ten to one power and two to another one. Not of zero.
    fn times(mut self, tens: i32, twos: i32) -> f64 {
        let mut power = twos + tens;
        if tens < 0 {
            // A division keeps 64 bits and more, after the 7/3 bits that each five takes.
            let room = (tens.unsigned_abs() as usize * 7 / 48 + 6).saturating_sub(self.length);
            self.parts.copy_within(..PARTS - room, room);
            self.parts.iter_mut().take(room).for_each(|part| *part = 0);
            self.length += room;
            power -= 16 * room as i32;
        }
        let mut fives = tens.unsigned_abs();
        while fives > 0 {
            let some = 5u16.pow(fives.min(FIVES));
            if tens > 0 {
                self.grow(some, 0)
            } else {
                self.shrink(some)
            }
            fives -= fives.min(FIVES);
        }
        // The first bit is set, so the first four parts are 64 bits that count.
        let up = self.used().last().map_or(0, |part| part.leading_zeros());
        self.grow(1 << up, 0);
        power += 16 * self.length as i32 - 64 - up as i32;
        let mut parts = self.parts.iter().take(self.length).rev();
        let bits = (0..4).fold(0, |bits, _| bits << 16 | parts.next().copied().unwrap_or(0) as u64);
        round(bits | (self.is_more || parts.any(|part| *part > 0)) as u64, power)
    }
}

/// The `f64` next to `bits` * 2^`power`. The highest bit is set, and the lowest one also when something below it was lost.
fn round(bits: u64, power: i32) -> f64 {
    // The power of the lowest of 53 bits. Below the smallest one, fewer bits are left.
    let last = (power + 11).max(-1074);
    let down = (last - power) as u32;
    if down > 64 {
        return 0.0;
    }
    let half = 1u64 << (down - 1);
    let kept = if down == 64 { 0 } else { bits >> down };
    let rest = if down == 64 { bits } else { bits & ((1 << down) - 1) };
    let kept = kept + (rest > half || rest == half && kept & 1 == 1) as u64;
    if last + 1074 >= 2046 {
        return f64::INFINITY;
    }
    // A carry out of the 53 bits ends in the exponent, where it belongs.
    let exponent = (last + 1074) as u64;
    f64::from_bits((exponent << 52) + kept)
}

/// Reads a number as a script writes it, without its `_`: `12`, `0x1F`, `1.5e-3`.
pub(crate) fn parse(text: &[u8]) -> Option<f64> {
    let (base, mut rest) = match text {
        [b'0', b'x' | b'X', digits @ ..] => (16, digits),
        [b'0', b'o' | b'O', digits @ ..] => (8, digits),
        [b'0', b'b' | b'B', digits @ ..] => (2, digits),
        _ => (10, text),
    };
    let mut big = Big::new(0);
    // Some digits go in together, because each time takes as long as the number is.
    let (mut some, mut size) = (0, 1);
    let mut count = 0;
    let mut tens = 0i32;
    let mut seen_point = false;
    while let [byte, after @ ..] = rest {
        if let Some(digit) = (*byte as char).to_digit(base) {
            if count < MOST_DIGITS {
                (some, size) = (some * base + digit, size * base);
                if size >= 4096 {
                    big.grow(size as u16, some as u16);
                    (some, size) = (0, 1);
                }
                count += (count > 0 || digit > 0) as usize;
            } else {
                big.is_more |= digit > 0;
                tens += 1;
            }
            tens -= seen_point as i32;
        } else if *byte == b'.' && base == 10 && !seen_point {
            seen_point = true;
        } else {
            break;
        }
        rest = after;
    }
    big.grow(size as u16, some as u16);
    if let [b'e' | b'E', after @ ..] = rest {
        let (down, after) = match after {
            [b'-', after @ ..] => (true, after),
            [b'+', after @ ..] => (false, after),
            _ => (false, after),
        };
        let mut power = 0i32;
        for byte in after {
            let digit = byte.checked_sub(b'0').filter(|digit| *digit < 10)?;
            power = (power * 10 + digit as i32).min(99_999);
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
    // Neither of the last two is near any `f64`, and both would take too long.
    match count as i32 + tens {
        _ if count == 0 => Some(0.0),
        _ if base != 10 => {
            Some(if tens > 0 || count as u32 * base.ilog2() > 1024 { f64::INFINITY } else { big.times(0, 0) })
        }
        ..-330 => Some(0.0),
        311.. => Some(f64::INFINITY),
        _ => Some(big.times(tens, 0)),
    }
}

/// The text of a number.
pub(crate) struct Digits {
    bytes: [u8; 68],
    /// Where the text starts: it is written from its end.
    start: usize,
}

impl Digits {
    /// What it takes to write a number, in the measure of [`add_work`](crate::memory::Memory::add_work).
    pub const WORK: usize = 500;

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
    let (bits, twos) = match exponent {
        0 => (fraction, -1074),
        _ => (fraction | 1 << 52, exponent - 1075),
    };
    // The power of two times the logarithm of 2 is the power of ten, or one less.
    let tens = ((bits.ilog2() as i32 + twos) * 78913) >> 18;
    let one_to_ten = Big::new(bits).times(-tens, twos);
    if one_to_ten < 10.0 { (one_to_ten, tens) } else { (Big::new(bits).times(-tens - 1, twos), tens + 1) }
}

/// The same as `as i64`. This core has no `f64` in hardware and the library compares the number three times first, which is
/// long for a list with thousands of numbers.
pub(crate) fn whole(number: f64) -> i64 {
    let bits = number.to_bits();
    let power = ((bits >> 52) as i32 & 0x7ff) - 1075;
    let digits = bits & ((1 << 52) - 1) | 1 << 52;
    let size = match power {
        ..-52 => 0,
        -52..0 => digits >> -power,
        0..=10 => digits << power,
        _ if bits << 1 > f64::INFINITY.to_bits() << 1 => 0,
        _ => i64::MAX as u64,
    } as i64;
    match (bits >> 63 == 1, size) {
        (true, i64::MAX) => i64::MIN,
        (true, _) => -size,
        _ => size,
    }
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
    // They say nothing, and a text can have thousands of them.
    let zeros = text.iter().take_while(|byte| **byte == b'0').count();
    text = text.get(zeros..).unwrap_or_default();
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
            "725460526942337e28",
            "8.5e-320",
            "9007199254740992.99999999999999999999999",
            "9007199254740993.00000000000000000000001",
        ] {
            assert_eq!(parse(number.as_bytes()), number.parse::<f64>().ok(), "{number}");
        }
        assert_eq!(parse(b"0xFFFFFFFFFF"), Some(1_099_511_627_775.0));
        assert_eq!(parse(b"0x200000000000011"), Some(0x200_0000_0000_0020_u64 as f64));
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
        fn any_digits_are_read_right(text in "[0-9]{1,30}(\\.[0-9]{1,30})?(e[+-]?[0-9]{1,3})?") {
            prop_assert_eq!(parse(text.as_bytes()), text.parse::<f64>().ok());
        }

        #[test]
        fn any_number_is_read_right(number in proptest::num::f64::POSITIVE | proptest::num::f64::SUBNORMAL) {
            prop_assert_eq!(parse(format!("{number:e}").as_bytes()), Some(number));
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
