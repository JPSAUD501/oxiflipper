// SPDX-License-Identifier: GPL-3.0-only

//! The part of `Math` that the runner always has, and where it reaches the rest.
//!
//! What needs no table of numbers is here. The [curves](crate::curves) are a file of their own, for scripts that use one,
//! and what can be made from those is JavaScript in `library/math.js`.

use crate::device::Code;
use crate::fault::{Fault, Missing, Raised};
use crate::machine::Machine;
use crate::number::{self, Digits};
use crate::object::PIECE;
use crate::value::{Tag, Value};
use crate::word::Word;

/// The numbers from here on have no fraction, and not every whole one is among them.
const WHOLE: f64 = (1u64 << 52) as f64;
/// The bits of a square root: those of a number, and one to round by.
const ROOT_BITS: u32 = 54;
/// The number of the power among the curves.
const POWER: u8 = 0;

fn truncated(number: f64) -> f64 {
    if number.abs() < WHOLE { (number::whole(number) as f64).copysign(number) } else { number }
}

fn floor(number: f64) -> f64 {
    let whole = truncated(number);
    if whole > number { whole - 1.0 } else { whole }
}

/// The nearest whole number, and the larger one from the middle.
fn rounded(number: f64) -> f64 {
    let below = floor(number);
    if number - below >= 0.5 { (below + 1.0).copysign(number) } else { below }
}

/// The square root, one bit after the other. It is the number next to it, as the standard wants.
fn root(number: f64) -> f64 {
    /// 2^54, which makes a number with less than 53 bits one that has them.
    const LIFT: f64 = (1u64 << 54) as f64;
    if number == 0.0 || number == f64::INFINITY {
        return number;
    }
    if number.is_nan() || number < 0.0 {
        return f64::NAN;
    }
    if number < f64::MIN_POSITIVE {
        return root(number * LIFT) / (1u64 << 27) as f64;
    }
    let bits = number.to_bits();
    let power = (bits >> 52) as i64 - 1023;
    let digits = (bits & ((1 << 52) - 1) | 1 << 52) << (power & 1);
    // Two bits of the number for each one of the root, the highest first.
    let mut left = digits << (64 - ROOT_BITS);
    let (mut root, mut rest) = (0u64, 0u64);
    for _ in 0..ROOT_BITS {
        rest = rest << 2 | left >> 62;
        left <<= 2;
        let next = root << 2 | 1;
        root <<= 1;
        if rest >= next {
            rest -= next;
            root |= 1;
        }
    }
    // It never ends in the middle of two numbers. The highest bit counts as one in the exponent.
    f64::from_bits(((((power >> 1) + 1022) as u64) << 52) + ((root + 1) >> 1))
}

/// `base` to a whole power, when that takes no curve: when the result is exact, or was rounded no more than twice.
fn power(base: f64, whole: i64) -> Option<f64> {
    let count = whole.unsigned_abs();
    // From 2^53 on every number is even.
    let is_odd = count & 1 == 1 && count < 1 << 53;
    let size = base.abs();
    let is_edge = size == 0.0 || !size.is_finite();
    let all = if whole == 0 {
        1.0
    } else if is_edge || count <= 3 {
        let square = if count == 1 { 1.0 } else { size * size };
        let all = if is_odd { square * size } else { square };
        if whole > 0 { all } else { (is_edge || all.is_normal()).then_some(1.0 / all)? }
    } else {
        number::power(size, whole)?
    };
    Some(if is_odd { all.copysign(base) } else { all })
}

/// Whether one number takes the place of another one as the largest or the smallest.
fn is_beyond(word: Word, one: f64, other: f64) -> bool {
    let (above, below) = if word == Word::Max { (one, other) } else { (other, one) };
    let is_zero = above == 0.0 && below == 0.0 && !above.is_sign_negative() && below.is_sign_negative();
    !other.is_nan() && (one.is_nan() || above > below || is_zero)
}

impl Machine<'_> {
    /// A function of `Math`, or one that only the library has. Its arguments are numbers.
    pub fn do_math(&mut self, word: Word, first: usize, count: usize) -> Result<Value, Raised> {
        let given =
            |machine: &Self, index| if index < count { machine.memory.stack(first + index) } else { Value::UNDEFINED };
        let value = given(self, 0);
        let result = match word {
            Word::Max | Word::Min if count == 0 => {
                if word == Word::Max {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                }
            }
            Word::Max | Word::Min => {
                let best = self.farthest(word, first, count)?;
                return Ok(self.memory.stack(first + best));
            }
            Word::Random => {
                let device = self.device()?;
                let (high, low) = ((device.random)() >> 5, (device.random)() >> 6);
                (high as f64 * (1u64 << 26) as f64 + low as f64) / (WHOLE * 2.0)
            }
            Word::Clock if count == 0 => (self.device()?.now)().map_or(f64::NAN, |now| now as f64),
            Word::Clock => (self.device()?.ahead)(number::whole(self.to_number(value)?)) as f64,
            Word::Curve => {
                let [x, y] = [1, 2].map(|index| self.to_number(given(self, index)));
                self.curve(value.as_int().unwrap_or(0) as u8, x?, y?)?
            }
            _ => {
                let number = self.to_number(value)?;
                match word {
                    Word::Abs => number.abs(),
                    Word::Ceil => -floor(-number),
                    Word::Floor => floor(number),
                    Word::Round => rounded(number),
                    Word::Sign if number == 0.0 || number.is_nan() => number,
                    Word::Sign => 1.0f64.copysign(number),
                    Word::Sqrt => {
                        self.memory.add_work(ROOT_BITS as usize / 4);
                        root(number)
                    }
                    _ => truncated(number),
                }
            }
        };
        self.new_number(result)
    }

    /// Which of the arguments is the largest or the smallest.
    fn farthest(&self, word: Word, first: usize, count: usize) -> Result<usize, Raised> {
        let task = &self.memory.task;
        let number = |index: usize| self.number(self.memory.stack(first + index)).unwrap_or(f64::NAN);
        let best = task.once(|| {
            let mut best = task.started().as_int().unwrap_or(0) as usize;
            for index in task.at()..count {
                if index.is_multiple_of(PIECE) {
                    task.start(Value::int(best as i32));
                    task.go_to(index)?;
                    self.memory.add_work(4 * PIECE);
                }
                if is_beyond(word, number(index), number(best)) {
                    best = index;
                }
            }
            Ok(Value::int(best as i32))
        })?;
        Ok(best.as_int().unwrap_or(0) as usize)
    }

    /// The first of the arguments that is not a number yet, for a function that takes any number of them.
    pub fn next_to_convert(&self, first: usize, count: usize) -> Result<Option<usize>, Raised> {
        let task = &self.memory.task;
        let found = task.once(|| {
            for index in task.at()..count {
                if index.is_multiple_of(PIECE) {
                    task.go_to(index)?;
                    self.memory.add_work(PIECE / 2);
                }
                let value = self.memory.stack(first + index);
                if !matches!(value.tag(), Tag::Int(_)) && self.number(value).is_none() {
                    return Ok(Value::int(index as i32));
                }
            }
            Ok(Value::NULL)
        })?;
        Ok(found.as_int().map(|index| index as usize))
    }

    fn device(&self) -> Result<&'static crate::device::Device, Raised> {
        self.classes.device().ok_or_else(|| self.memory.raise(Fault::Unsupported(Missing::NotYet)))
    }

    /// One of the [curves](crate::curves::curve). The step gives up when it takes the file to know that.
    fn curve(&mut self, which: u8, x: f64, y: f64) -> Result<f64, Raised> {
        let Some(curve) = self.classes.curves() else {
            self.needs_code = Some(Code::Curves);
            return Err(self.memory.raise(Fault::Busy));
        };
        self.needs_code = None;
        self.memory.add_work(Digits::WORK);
        Ok(curve(which, x, y))
    }

    /// `base ** power`
    pub fn power(&mut self, base: f64, power: f64) -> Result<f64, Raised> {
        if power.is_nan() || power.is_infinite() && base.abs() == 1.0 {
            return Ok(f64::NAN);
        }
        let whole = number::whole(power);
        match self::power(base, whole).filter(|_| whole as f64 == power) {
            Some(result) => Ok(result),
            None => self.curve(POWER, base, power),
        }
    }
}
