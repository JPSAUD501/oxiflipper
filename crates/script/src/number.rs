// SPDX-License-Identifier: GPL-3.0-only

//! Numbers and their text. `core` can do both, and takes more flash for it than the whole machine.

/// The digits of a number that count, where the standard asks for 20. What comes after them only says that it is a little
/// more. An `f64` can be told from the next one by 767, but to read so many takes longer than a turn.
const MOST_DIGITS: usize = 80;
/// 16 bits each. The largest is one of [`based`] or the largest `f64`, once it has room for [`Big::times`].
const PARTS: usize = 90;
/// 5^13 is the last one that 32 bits hold, and 5^6 the last one for 16.
const FIVES: u32 = 13;
const DIVIDED_FIVES: u32 = 6;

/// A number that is as large as it has to be, for the way between two and ten. An `f64` that is rounded once from it is the
/// right one, however many tens are in between.
struct Big {
    /// From the lowest one. Those above `length` are 0, and the one below it is not.
    parts: [u16; PARTS],
    length: usize,
    /// The power of two that the parts are to be taken times.
    power: i32,
    /// Something below the lowest bit was lost.
    is_more: bool,
}

impl Big {
    fn new(mut number: u64) -> Self {
        let mut big = Self { parts: [0; PARTS], length: 0, power: 0, is_more: false };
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
    fn grow(&mut self, by: u32, mut more: u32) {
        for part in self.used() {
            let all = *part as u64 * by as u64 + more as u64;
            *part = all as u16;
            more = (all >> 16) as u32;
        }
        while more > 0 {
            self.push(more as u16);
            more >>= 16;
        }
    }

    /// Divides, and gives what is left.
    fn shrink(&mut self, by: u16) -> u16 {
        let mut rest = 0;
        for part in self.used().iter_mut().rev() {
            let all = rest << 16 | *part as u32;
            *part = (all / by as u32) as u16;
            rest = all % by as u32;
        }
        while self.used().last() == Some(&0) {
            self.length -= 1;
        }
        rest as u16
    }

    /// Puts so many parts below the lowest one.
    fn lift(&mut self, parts: usize) {
        let parts = parts.min(PARTS - self.length);
        self.parts.copy_within(..PARTS - parts, parts);
        self.parts.iter_mut().take(parts).for_each(|part| *part = 0);
        self.length += parts;
        self.power -= 16 * parts as i32;
    }

    /// Times ten to one power and two to another one. A division leaves at least so many parts.
    fn times(mut self, tens: i32, twos: i32, kept: usize) -> Self {
        self.power += twos + tens;
        let mut fives = tens.unsigned_abs();
        if tens < 0 {
            // Each five takes 7/3 bits.
            self.lift((fives as usize * 7 / 48 + kept).saturating_sub(self.length));
            while fives > 0 {
                let some = fives.min(DIVIDED_FIVES);
                self.is_more |= self.shrink(5u16.pow(some)) > 0;
                fives -= some;
            }
        }
        while fives > 0 {
            let some = fives.min(FIVES);
            self.grow(5u32.pow(some), 0);
            fives -= some;
        }
        self
    }

    /// The `f64` next to it. Not of zero.
    fn rounded(mut self) -> f64 {
        // The first bit is set, so the first four parts are 64 bits that count.
        let up = self.used().last().map_or(0, |part| part.leading_zeros());
        self.grow(1 << up, 0);
        let power = self.power + 16 * self.length as i32 - 64 - up as i32;
        let mut parts = self.parts.iter().take(self.length).rev();
        let bits = (0..4).fold(0, |bits, _| bits << 16 | parts.next().copied().unwrap_or(0) as u64);
        round(bits | (self.is_more || parts.any(|part| *part > 0)) as u64, power)
    }

    /// Makes 1 the lowest bit of a part.
    fn align(&mut self) {
        let up = self.power.rem_euclid(16);
        self.grow(1 << up, 0);
        self.power -= up;
    }

    /// The 32 bits from this power of two on, once it is [aligned](Self::align).
    fn window(&self, from: i32) -> u32 {
        let part = |from: i32| {
            let index = usize::try_from(from - self.power).ok().map(|bits| bits / 16);
            index.and_then(|index| self.parts.get(index)).copied().unwrap_or(0) as u32
        };
        part(from) | part(from + 16) << 16
    }

    /// The whole number next to it, and the larger one from the middle.
    fn whole(mut self) -> Self {
        self.align();
        if self.power >= 0 {
            self.lift(self.power as usize / 16);
            return self;
        }
        let below = (self.power.unsigned_abs() / 16) as usize;
        let is_up = self.parts.get(below - 1).is_some_and(|part| *part >= 1 << 15);
        self.parts.copy_within(below.min(PARTS).., 0);
        self.parts.iter_mut().rev().take(below).for_each(|part| *part = 0);
        self.length = self.length.saturating_sub(below);
        self.power = 0;
        self.grow(1, is_up as u32);
        self
    }

    /// Writes a whole number up to the end of some bytes, and says where it starts. Zero has no digits.
    fn write(mut self, base: u8, bytes: &mut [u8]) -> usize {
        let mut start = bytes.len();
        // Some digits at a time, because each time takes as long as the number is.
        let (mut some, mut size) = (0, 1u16);
        while let Some(next) = size.checked_mul(base as u16) {
            (some, size) = (some + 1, next);
        }
        while self.length > 0 {
            let mut rest = self.shrink(size);
            for _ in 0..some {
                if self.length == 0 && rest == 0 {
                    break;
                }
                start = start.saturating_sub(1);
                if let Some(place) = bytes.get_mut(start) {
                    *place = letter((rest % base as u16) as u8);
                }
                rest /= base as u16;
            }
        }
        start
    }
}

/// The digit for a number under 36.
fn letter(digit: u8) -> u8 {
    if digit < 10 { b'0' + digit } else { b'a' + digit - 10 }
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

/// The number that a text starts with, in a base from 2 to 36 and without a sign, and how many bytes it takes.
pub(crate) fn based(text: &[u8], base: u32) -> (f64, usize) {
    // No `f64` is as large as this, and the parts would run out.
    const TOO_LONG: usize = 1024 / 16 + 3;
    let mut big = Big::new(0);
    // Some digits go in together, because each time takes as long as the number is.
    let (mut some, mut size) = (0, 1);
    let mut used = 0;
    while let Some(digit) = text.get(used).and_then(|byte| (*byte as char).to_digit(base)) {
        used += 1;
        (some, size) = (some * base + digit, size * base);
        if size >= 1 << 24 {
            if big.length < TOO_LONG {
                big.grow(size, some);
            }
            (some, size) = (0, 1);
        }
    }
    big.grow(size, some);
    let number = match big.length {
        0 => 0.0,
        TOO_LONG.. => f64::INFINITY,
        _ => big.rounded(),
    };
    (number, used)
}

/// The number that a text starts with, such as `12`, `.5` or `1.5e-3`, and how many bytes it takes: none if there is none.
pub(crate) fn decimal(text: &[u8]) -> (f64, usize) {
    let mut big = Big::new(0);
    let (mut some, mut size) = (0, 1);
    let mut count = 0;
    let mut tens = 0i32;
    let mut seen_point = false;
    let mut used = 0;
    for &byte in text {
        if byte.is_ascii_digit() {
            let digit = (byte - b'0') as u32;
            if count < MOST_DIGITS {
                (some, size) = (some * 10 + digit, size * 10);
                if size >= 1_000_000_000 {
                    big.grow(size, some);
                    (some, size) = (0, 1);
                }
                count += (count > 0 || digit > 0) as usize;
            } else {
                big.is_more |= digit > 0;
                tens += 1;
            }
            tens -= seen_point as i32;
        } else if byte == b'.' && !seen_point {
            seen_point = true;
        } else {
            break;
        }
        used += 1;
    }
    big.grow(size, some);
    if used == seen_point as usize {
        return (0.0, 0);
    }
    if let Some([b'e' | b'E', after @ ..]) = text.get(used..) {
        let sign = matches!(after, [b'-' | b'+', ..]) as usize;
        let digits = after.get(sign..).unwrap_or_default().iter().take_while(|byte| byte.is_ascii_digit());
        let size = digits.clone().count();
        let power = digits.fold(0i32, |power, byte| (power * 10 + (byte - b'0') as i32).min(99_999));
        if size > 0 {
            tens += if after.first() == Some(&b'-') { -power } else { power };
            used += 1 + sign + size;
        }
    }
    // Neither of the last two is near any `f64`, and both would take too long.
    let number = match count as i32 + tens {
        _ if count == 0 => 0.0,
        ..-330 => 0.0,
        311.. => f64::INFINITY,
        _ => big.times(tens, 0, 6).rounded(),
    };
    (number, used)
}

/// The base that the start of a text says.
fn said_base(text: &[u8]) -> u32 {
    match text {
        [b'0', b'x' | b'X', ..] => 16,
        [b'0', b'o' | b'O', ..] => 8,
        [b'0', b'b' | b'B', ..] => 2,
        _ => 10,
    }
}

/// Reads a number as a script writes it, without its `_`: `12`, `0x1F`, `1.5e-3`.
pub(crate) fn parse(text: &[u8]) -> Option<f64> {
    let (digits, (number, used)) = match said_base(text) {
        10 => (text, decimal(text)),
        base => {
            let digits = text.get(2..).unwrap_or_default();
            (digits, based(digits, base))
        }
    };
    (used > 0 && used == digits.len()).then_some(number)
}

/// What `Number` makes of a text without spaces around it.
pub(crate) fn of_text(text: &[u8]) -> f64 {
    let size = match text {
        [] => return 0.0,
        [b'-' | b'+', size @ ..] if said_base(size) == 10 => size,
        _ => text,
    };
    let number = if size == b"Infinity" { f64::INFINITY } else { parse(size).unwrap_or(f64::NAN) };
    if text.first() == Some(&b'-') { -number } else { number }
}

/// What `parseFloat` makes of a text without spaces in front of it.
pub(crate) fn float(text: &[u8]) -> f64 {
    let size = text.strip_prefix(b"-").or(text.strip_prefix(b"+")).unwrap_or(text);
    let number = match decimal(size) {
        _ if size.starts_with(b"Infinity") => f64::INFINITY,
        (_, 0) => f64::NAN,
        (number, _) => number,
    };
    if text.first() == Some(&b'-') { -number } else { number }
}

/// What `parseInt` finds in front of the digits: the base, and where the digits start. For base 0 the text says it.
pub(crate) fn int_head(text: &[u8], base: u32) -> (u32, usize) {
    let sign = matches!(text, [b'-' | b'+', ..]) as usize;
    match said_base(text.get(sign..).unwrap_or_default()) {
        16 if matches!(base, 0 | 16) => (16, sign + 2),
        _ => (if base == 0 { 10 } else { base }, sign),
    }
}

/// The bits of a number and the power of two that they are to be taken times. The sign is left out.
fn split(number: f64) -> (u64, i32) {
    let bits = number.to_bits();
    let exponent = (bits >> 52) as i32 & 0x7ff;
    let fraction = bits & ((1 << 52) - 1);
    match exponent {
        0 => (fraction, -1074),
        _ => (fraction | 1 << 52, exponent - 1075),
    }
}

/// A number above 0 to a whole power, if that is exact, or the one next to it that a single division gives.
pub(crate) fn power(size: f64, whole: i64) -> Option<f64> {
    let (bits, twos) = split(size);
    let zeros = bits.trailing_zeros();
    let odd = bits >> zeros;
    // No `f64` is as large as the last of these, or as small.
    let twos = |count: i64| (twos as i64 + zeros as i64).saturating_mul(count).clamp(-4000, 4000) as i32;
    if odd == 1 {
        return Some(round(1 << 63, twos(whole) - 63));
    }
    let count = whole.unsigned_abs();
    // 3^34 has more than 53 bits.
    if count > 33 {
        return None;
    }
    let all = (0..count).try_fold(1u64, |all, _| all.checked_mul(odd)).filter(|all| *all < 1 << 53)?;
    let free = all.leading_zeros();
    let all = round(all << free, twos(count as i64) - free as i32);
    if whole > 0 { Some(all) } else { all.is_normal().then_some(1.0 / all) }
}

/// How many tens a number has, or one less.
fn tens_in(bits: u64, twos: i32) -> i32 {
    ((bits.max(1).ilog2() as i32 + twos) * 78913) >> 18
}

/// The fewest digits that are read back as the same number, and how many tens they are to be taken times. Of those that are
/// as few, they are the ones next to the number. Not of zero, nor of what is no number.
fn fewest(number: f64) -> (u64, i32) {
    let (bits, twos) = split(number);
    // With so many tens less, the number has 17 or 18 digits before the point, and one of them is always enough.
    let tens = tens_in(bits, twos) - 16;
    let mut quarter = Big::new(1).times(-tens, twos - 2, 10);
    quarter.align();
    let quarter: [u32; 6] = core::array::from_fn(|index| quarter.window(32 * index as i32 - 128));
    // So many quarters of the last bit: the whole part, and the first bits after the point.
    let quarters = |count: u64| {
        let mut all = [0u32; 8];
        for (from, count) in [count as u32, (count >> 32) as u32].into_iter().enumerate() {
            let mut more = 0;
            for (place, part) in all.iter_mut().skip(from).zip(quarter.into_iter().chain([0])) {
                more += *place as u64 + part as u64 * count as u64;
                *place = more as u32;
                more >>= 32;
            }
        }
        let [a, b, c, d, e, f, ..] = all.map(|part| part as u128);
        // What was cut off is less than 2^-72. A number that is not whole is never as near as that to a whole one.
        let (fraction, is_whole) = (d << 96 | c << 64 | b << 32 | a).overflowing_add(1 << 56);
        let whole = (f << 32 | e) as u64 + is_whole as u64;
        (whole, (fraction >> 64) as u64 | (fraction as u64 >> 56 > 0) as u64)
    };
    // Up to the middle between it and its neighbors. The one below is nearer where the powers change.
    let below = if bits == 1 << 52 && twos > -1074 { 1 } else { 2 };
    let (value, fraction) = quarters(4 * bits);
    let (least, over_least) = quarters(4 * bits - below);
    let (most, over_most) = quarters(4 * bits + 2);
    // A middle is read as the even one of the two.
    let is_even = bits & 1 == 0;
    let least = least + !(is_even && over_least == 0) as u64;
    let most = most - (!is_even && over_most == 0) as u64;
    let (mut size, mut dropped) = (1_000_000_000_000_000_000u64, 18);
    while size > 1 && most / size * size < least {
        (size, dropped) = (size / 10, dropped - 1);
    }
    let digits = value / size;
    let rest = ((value % size) as u128) << 64 | fraction as u128;
    let half = (size as u128) << 63;
    let digits = digits + (rest > half || rest == half && digits & 1 == 1) as u64;
    let digits = digits + (digits * size < least) as u64;
    (digits - (digits * size > most) as u64, tens + dropped)
}

/// The sign, 21 digits, the point and 100 more digits.
const LONGEST: usize = 124;

/// The text of a number.
pub(crate) struct Digits {
    bytes: [u8; LONGEST],
    length: usize,
}

impl Digits {
    /// What it takes to write a fraction, in the measure of [`add_work`](crate::memory::Memory::add_work).
    pub const WORK: usize = 500;

    pub fn text(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }

    fn put(&mut self, text: &[u8]) {
        for byte in text {
            if let Some(place) = self.bytes.get_mut(self.length) {
                *place = *byte;
                self.length += 1;
            }
        }
    }

    fn put_zeros(&mut self, count: usize) {
        for _ in 0..count {
            self.put(b"0");
        }
    }

    /// What there is before any digit, and whether that is all.
    fn start(number: f64) -> (Self, bool) {
        let mut digits = Self { bytes: [0; LONGEST], length: 0 };
        if number.is_nan() {
            digits.put(b"NaN");
        } else if number < 0.0 {
            digits.put(b"-");
        }
        if number.abs() == f64::INFINITY {
            digits.put(b"Infinity");
        }
        (digits, !number.is_finite())
    }

    /// Digits with the point behind so many of them, and with zeros where it is outside of them.
    fn put_plain(&mut self, digits: &[u8], point: i32) {
        let before = point.max(0) as usize;
        self.put(digits.get(..before).unwrap_or(digits));
        self.put_zeros(before.saturating_sub(digits.len()));
        if before == 0 {
            self.put(b"0");
        }
        if digits.len() as i32 > point {
            self.put(b".");
            self.put_zeros(point.min(0).unsigned_abs() as usize);
            self.put(digits.get(before..).unwrap_or_default());
        }
    }

    /// Digits with the point behind the first one, and how many tens there are.
    fn put_with_tens(&mut self, digits: &[u8], tens: i32) {
        self.put_plain(digits, 1);
        self.put(if tens < 0 { b"e-" } else { b"e+" });
        let mut bytes = [0; 4];
        let start = Big::new(tens.unsigned_abs() as u64).write(10, &mut bytes);
        self.put(if tens == 0 { b"0" } else { bytes.get(start..).unwrap_or_default() });
    }

    pub fn whole(number: i64) -> Self {
        let (mut digits, _) = Self::start(number as f64);
        let (bytes, start) = written(number.unsigned_abs());
        digits.put(bytes.get(start..).unwrap_or_default());
        digits
    }

    /// As a script sees a number: the fewest digits that give it back.
    pub fn of(number: f64) -> Self {
        let whole = whole(number);
        if whole.unsigned_abs() < 1 << 53 && whole as f64 == number {
            return Self::whole(whole);
        }
        Self::shortest(number, false)
    }

    /// The fewest digits that give a number back, with a power of ten where it needs one, or always.
    pub fn shortest(number: f64, has_tens: bool) -> Self {
        let (mut digits, is_all) = Self::start(number);
        if !is_all {
            let (few, tens) = if number == 0.0 { (0, 0) } else { fewest(number) };
            let (bytes, start) = written(few);
            let all = bytes.get(start..).unwrap_or_default();
            match all.len() as i32 + tens {
                point @ -5..=21 if !has_tens => digits.put_plain(all, point),
                point => digits.put_with_tens(all, point - 1),
            }
        }
        digits
    }

    /// So many digits, and the exact ones.
    pub fn counted(number: f64, count: Count) -> Self {
        let (mut digits, is_all) = Self::start(number);
        if is_all {
            return digits;
        }
        let (bits, twos) = split(number);
        let most = match count {
            Count::Places(_) => LONGEST,
            Count::All(count) | Count::WithTens(count) => count,
        };
        let mut places = match count {
            Count::Places(places) => places as i32,
            _ => most as i32 - 1 - if bits == 0 { 0 } else { tens_in(bits, twos) },
        };
        let mut bytes = [b'0'; LONGEST];
        let start = loop {
            // 100 digits have 333 bits.
            let start = Big::new(bits).times(places, twos, 22).whole().write(10, &mut bytes);
            if LONGEST - start <= most {
                break start;
            }
            places -= 1;
        };
        let start = if matches!(count, Count::Places(_)) { start } else { LONGEST - most };
        let all = bytes.get(start..).unwrap_or_default();
        let point = all.len() as i32 - places;
        match count {
            Count::All(count) if (-5..=count as i32).contains(&point) => digits.put_plain(all, point),
            Count::Places(_) => digits.put_plain(all, point),
            _ => digits.put_with_tens(all, point - 1),
        }
        digits
    }
}

/// What the digits of a number are counted by, up to 100 or 101 of them.
#[derive(Clone, Copy)]
pub(crate) enum Count {
    /// Those after the point, as `toFixed` does it. The number is less than 10^21.
    Places(usize),
    /// All of them, from 1 on, as `toPrecision` does it.
    All(usize),
    /// The same, and always with a power of ten, as `toExponential` does it.
    WithTens(usize),
}

/// What is left of a division, with the sign of the first number. The library takes 3 KB for the same.
pub(crate) fn remainder(left: f64, right: f64) -> f64 {
    let ((mut rest, from), (by, to)) = (split(left), split(right));
    if !left.is_finite() || right.is_nan() || by == 0 {
        return f64::NAN;
    }
    // Then the second one is larger, or infinite.
    if from < to {
        return left;
    }
    rest %= by;
    for _ in to..from {
        rest <<= 1;
        if rest >= by {
            rest -= by;
        }
    }
    let up = rest.leading_zeros();
    let size = if rest == 0 { 0.0 } else { round(rest << up, to - up as i32) };
    size.copysign(left)
}

/// The digits of a whole number, up to the end of the bytes, and where they start.
fn written(mut number: u64) -> ([u8; 20], usize) {
    let mut bytes = [b'0'; 20];
    let mut start = bytes.len();
    for place in bytes.iter_mut().rev() {
        *place = b'0' + (number % 10) as u8;
        number /= 10;
        start -= 1;
        if number == 0 {
            break;
        }
    }
    (bytes, start)
}

/// Room for the sign and the digits before the point: for a number with something behind it, which is less than 2^53, and for
/// any other.
const BEFORE_FRACTION: usize = 54;
const WHOLE: usize = 1025;
/// The smallest number has the most digits, in base 2.
const IN_BASE: usize = BEFORE_FRACTION + 1075;

/// The text of a finite number in a base from 2 to 36. The whole part is exact, and a fraction ends where the number is told
/// from its neighbors.
pub(crate) fn in_base<T>(number: f64, base: u8, then: impl FnOnce(&[u8]) -> T) -> T {
    let mut bytes = [b'0'; IN_BASE];
    let size = number.abs();
    let (bits, twos) = split(size);
    let (point, end, before) = if twos < 0 {
        let whole = self::whole(size);
        let after = bytes.get_mut(BEFORE_FRACTION..).unwrap_or_default();
        let (used, is_up) = put_fraction(size, size - whole as f64, base, after);
        (BEFORE_FRACTION, BEFORE_FRACTION + used, Big::new(whole as u64 + is_up as u64))
    } else {
        (WHOLE, WHOLE, Big::new(bits).times(0, twos, 0).whole())
    };
    let before = before.write(base, bytes.get_mut(..point).unwrap_or_default());
    let mut start = before.min(point - 1);
    if number < 0.0 {
        start = start.saturating_sub(1);
        if let Some(place) = bytes.get_mut(start) {
            *place = b'-';
        }
    }
    then(bytes.get(start..end).unwrap_or_default())
}

/// Writes the point and what is behind it, into bytes that are all `0`. Says how many it took, and whether the number was
/// rounded up to the next whole one.
fn put_fraction(size: f64, mut rest: f64, base: u8, bytes: &mut [u8]) -> (usize, bool) {
    // Half the way to the next number, which grows with the digits.
    let mut gap = ((f64::from_bits(size.to_bits() + 1) - size) * 0.5).max(f64::from_bits(1));
    if rest < gap {
        return (0, false);
    }
    if let Some(place) = bytes.first_mut() {
        *place = b'.';
    }
    let mut used = 1;
    // The first zeros of a small number go together: there can be a thousand.
    let zeros = 24 / (base.ilog2() + 1);
    let by = (base as u32).pow(zeros) as f64;
    while rest < 1.0 / (1u128 << 64) as f64 {
        (rest, gap) = (rest * by, gap * by);
        used += zeros as usize;
    }
    while rest >= gap {
        (rest, gap) = (rest * base as f64, gap * base as f64);
        let digit = whole(rest) as u8;
        rest -= digit as f64;
        if let Some(place) = bytes.get_mut(used) {
            *place = letter(digit);
        }
        used += 1;
        if (rest > 0.5 || rest == 0.5 && digit & 1 == 1) && rest + gap > 1.0 {
            while let Some(last) = bytes.get_mut(1..used).and_then(<[u8]>::last_mut) {
                let digit = (*last as char).to_digit(36).unwrap_or(0) as u8 + 1;
                if digit < base {
                    *last = letter(digit);
                    return (used, false);
                }
                used -= 1;
            }
            return (0, true);
        }
    }
    (used, false)
}

/// The same as `as i64`. This core has no `f64` in hardware and the library compares the number three times first, which is
/// long, and takes as much code as this at every place where it is done.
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

/// The lowest 32 bits of a number without its fraction, and those of 2^32 more when it is negative.
pub(crate) fn low_bits(number: f64) -> u32 {
    let (bits, power) = split(number);
    let size = match power {
        ..0 => bits.checked_shr(power.unsigned_abs()).unwrap_or(0),
        0..32 => bits << power,
        _ => 0,
    } as u32;
    if number < 0.0 { size.wrapping_neg() } else { size }
}

#[cfg(test)]
mod tests {
    use std::format;
    use std::string::{String, ToString};

    use super::*;
    use proptest::prelude::*;

    fn text(digits: Digits) -> String {
        String::from_utf8_lossy(digits.text()).into_owned()
    }

    fn based_text(number: f64, base: u8) -> String {
        in_base(number, base, |text| String::from_utf8_lossy(text).into_owned())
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
        assert_eq!(parse(format!("0x1{}", "0".repeat(2000)).as_bytes()), Some(f64::INFINITY));
        assert_eq!(parse(b"5."), Some(5.0));
        for broken in ["", ".", "1e", "1e+", "0x", "0x1g", "1.toString", "12ab", "1e5.2"] {
            assert_eq!(parse(broken.as_bytes()), None, "{broken}");
        }
    }

    #[test]
    fn a_number_is_shown_as_the_standard_says() {
        for (number, shown) in [
            (-0.0, "0"),
            (0.1 + 0.2, "0.30000000000000004"),
            (-1.5, "-1.5"),
            (1e21, "1e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (1.5e-7, "1.5e-7"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (2f64.powi(60), "1152921504606847000"),
            (f64::NEG_INFINITY, "-Infinity"),
            (f64::NAN, "NaN"),
        ] {
            assert_eq!(text(Digits::of(number)), shown);
        }
    }

    #[test]
    fn a_number_has_as_many_digits_as_were_asked_for() {
        for (digits, shown) in [
            (Digits::counted(0.0, Count::Places(0)), "0"),
            (Digits::counted(-0.0, Count::Places(2)), "0.00"),
            (Digits::counted(-1e-9, Count::Places(2)), "-0.00"),
            (Digits::counted(1.005, Count::Places(2)), "1.00"),
            (Digits::counted(2.5, Count::Places(0)), "3"),
            (Digits::counted(0.5, Count::Places(0)), "1"),
            (Digits::counted(123.456, Count::All(4)), "123.5"),
            (Digits::counted(0.000001, Count::All(2)), "0.0000010"),
            (Digits::counted(1e-7, Count::All(2)), "1.0e-7"),
            (Digits::counted(1e21, Count::All(3)), "1.00e+21"),
            (Digits::counted(99.99, Count::All(3)), "100"),
            (Digits::counted(-0.0, Count::All(3)), "0.00"),
            (Digits::counted(0.0, Count::WithTens(3)), "0.00e+0"),
            (Digits::shortest(0.0, true), "0e+0"),
            (Digits::counted(12345.0, Count::WithTens(3)), "1.23e+4"),
            (Digits::shortest(12345.0, true), "1.2345e+4"),
            (
                Digits::counted(1e300, Count::All(100)),
                "1.000000000000000052504760255204420248704468581108159154915854115511802457988908195786371375080447864e+300",
            ),
        ] {
            assert_eq!(text(digits), shown);
        }
    }

    #[test]
    fn a_number_is_shown_in_any_base() {
        for (number, base, shown) in [
            (0.0, 2, "0"),
            (-123.0, 16, "-7b"),
            (255.9, 16, "ff.e66666666668"),
            (1e-7, 3, "0.000000000000001102202000221202012122200220020101"),
            (0.1, 2, "0.0001100110011001100110011001100110011001100110011001101"),
            (-255.5, 36, "-73.i"),
            (1e21, 16, "3635c9adc5dea00000"),
        ] {
            assert_eq!(based_text(number, base), shown);
        }
        assert_eq!(based_text(-5e-324, 2).len(), 1077);
        assert_eq!(based_text(-f64::MAX, 2).len(), 1025);
    }

    #[test]
    fn the_low_bits_are_those_of_a_whole_number() {
        for (number, bits) in [
            (-1.9, u32::MAX),
            (4294967297.5, 1),
            (-4294967297.0, u32::MAX),
            (2f64.powi(84) + 2f64.powi(32), 0),
            (2f64.powi(52) + 7.0, 7),
            (2f64.powi(53) + 6.0, 6),
            (f64::NAN, 0),
            (f64::INFINITY, 0),
            (5e-324, 0),
        ] {
            assert_eq!(low_bits(number), bits, "{number}");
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
        fn any_number_has_the_digits_that_the_standard_library_finds(
            number in proptest::num::f64::POSITIVE | proptest::num::f64::SUBNORMAL
        ) {
            let shown = text(Digits::shortest(number.abs(), true)).replace("e+", "e");
            prop_assert_eq!(shown, format!("{:e}", number.abs()));
        }

        #[test]
        fn any_number_is_rounded_right(number in -1e18f64..1e18, places in 0usize..=100) {
            let shown = format!("{number:.places$}");
            // The standard library rounds the exact middle to the even digit.
            prop_assume!(format!("{number:.1100}").trim_end_matches('0').len() != shown.len() + 1);
            prop_assert_eq!(text(Digits::counted(number, Count::Places(places))), shown);
        }

        #[test]
        fn what_is_left_of_a_division_is_exact(left in proptest::num::f64::ANY, right in proptest::num::f64::ANY) {
            for (left, right) in [(left, right), (left, left * 1.0e-3), (left, f64::from_bits(right.to_bits() >> 12))] {
                let (rest, meant) = (remainder(left, right), left % right);
                prop_assert!(rest.to_bits() == meant.to_bits() || rest.is_nan() && meant.is_nan(), "{left:e} {right:e}");
            }
        }

        #[test]
        fn a_power_of_two_has_the_fewest_digits(power in 1u64..2047) {
            let number = f64::from_bits(power << 52);
            let shown = text(Digits::shortest(number, true)).replace("e+", "e");
            prop_assert_eq!(shown.parse::<f64>(), Ok(number));
            prop_assert!(shown.len() <= format!("{number:e}").len(), "{} {}", shown, number.to_string());
        }
    }
}
