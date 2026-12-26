// SPDX-License-Identifier: GPL-3.0-only

//! The functions of TinyExpr, by its names. `pow` is the key "^" here, and `log10` is `log`, as it is there.

use oxiflipper_keypad::tidy;

use crate::work::Trouble;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Function {
    Sqrt,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sinh,
    Cosh,
    Tanh,
    Ln,
    Log,
    Exp,
    Abs,
    Floor,
    Ceil,
    Fac,
    Ncr,
    Npr,
}

/// The largest that is counted one by one: the factorial of the next one is too large.
const MOST_FACTORS: f64 = 170.0;
/// What the 16th digit of an angle is worth. It is never exact, so the sine of π comes out as this and not as zero.
const LAST_DIGIT: f64 = 1.2e-16;

impl Function {
    pub const ALL: [Self; 20] = [
        Self::Sqrt,
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Asin,
        Self::Acos,
        Self::Atan,
        Self::Atan2,
        Self::Sinh,
        Self::Cosh,
        Self::Tanh,
        Self::Ln,
        Self::Log,
        Self::Exp,
        Self::Abs,
        Self::Floor,
        Self::Ceil,
        Self::Fac,
        Self::Ncr,
        Self::Npr,
    ];

    pub const fn with_bracket(self) -> &'static str {
        match self {
            Self::Sqrt => "sqrt(",
            Self::Sin => "sin(",
            Self::Cos => "cos(",
            Self::Tan => "tan(",
            Self::Asin => "asin(",
            Self::Acos => "acos(",
            Self::Atan => "atan(",
            Self::Atan2 => "atan2(",
            Self::Sinh => "sinh(",
            Self::Cosh => "cosh(",
            Self::Tanh => "tanh(",
            Self::Ln => "ln(",
            Self::Log => "log(",
            Self::Exp => "exp(",
            Self::Abs => "abs(",
            Self::Floor => "floor(",
            Self::Ceil => "ceil(",
            Self::Fac => "fac(",
            Self::Ncr => "ncr(",
            Self::Npr => "npr(",
        }
    }

    pub const fn takes_two(self) -> bool {
        matches!(self, Self::Atan2 | Self::Ncr | Self::Npr)
    }

    /// `second` is only looked at when it takes two.
    pub fn of(self, first: f64, second: f64) -> Result<f64, Trouble> {
        let value = match self {
            Self::Sqrt => libm::sqrt(first),
            Self::Sin => sine(first),
            Self::Cos => cosine(first),
            Self::Tan if cosine(first) == 0.0 => return Err(Trouble::NoAnswer),
            Self::Tan if sine(first) == 0.0 => 0.0,
            Self::Tan => libm::tan(first),
            Self::Asin => libm::asin(first),
            Self::Acos => libm::acos(first),
            Self::Atan => libm::atan(first),
            Self::Atan2 => libm::atan2(first, second),
            Self::Sinh => libm::sinh(first),
            Self::Cosh => libm::cosh(first),
            Self::Tanh => libm::tanh(first),
            Self::Ln | Self::Log if first <= 0.0 => return Err(Trouble::NoAnswer),
            Self::Ln => libm::log(first),
            Self::Log => libm::log10(first),
            Self::Exp => match libm::exp(first) {
                0.0 => return Err(Trouble::AlmostZero),
                value => value,
            },
            Self::Abs => libm::fabs(first),
            // 4.35 × 100 is a little less than 435 in here, and nobody sees that.
            Self::Floor => libm::floor(tidy(first)),
            Self::Ceil => libm::ceil(tidy(first)),
            Self::Fac => factors(first, first)?,
            Self::Ncr => ways(first, second)?,
            Self::Npr => factors(first, second)?,
        };
        Ok(value)
    }
}

fn exact_zero(value: f64, angle: f64) -> f64 {
    let is_zero = value.abs() < 1e-9 && value.abs() <= angle.abs() * LAST_DIGIT;
    if is_zero && angle != 0.0 { 0.0 } else { value }
}

fn sine(angle: f64) -> f64 {
    exact_zero(libm::sin(angle), angle)
}

fn cosine(angle: f64) -> f64 {
    exact_zero(libm::cos(angle), angle)
}

/// How many, when that is something that can be counted.
fn whole(value: f64) -> Result<f64, Trouble> {
    let value = tidy(value);
    if value >= 0.0 && libm::floor(value) == value { Ok(value) } else { Err(Trouble::NoAnswer) }
}

/// `n × (n − 1) × …`, with this many factors.
fn factors(n: f64, count: f64) -> Result<f64, Trouble> {
    let (n, count) = (whole(n)?, whole(count)?);
    if count > n {
        return Err(Trouble::NoAnswer);
    }
    // Each factor but the last few is two or more, so no more of them than this fit.
    if count > MOST_FACTORS {
        return Err(Trouble::TooLarge);
    }
    Ok((0..count as u32).fold(1.0, |product, at| product * (n - f64::from(at))))
}

fn ways(n: f64, count: f64) -> Result<f64, Trouble> {
    let (n, count) = (whole(n)?, whole(count)?);
    if count > n {
        return Err(Trouble::NoAnswer);
    }
    let count = count.min(n - count);
    let (mut ways, mut at) = (1.0, 1.0);
    // Each step makes it at least twice as many, so it is too large soon enough.
    while at <= count && ways < f64::INFINITY {
        ways = ways * (n - count + at) / at;
        at += 1.0;
    }
    Ok(ways)
}
