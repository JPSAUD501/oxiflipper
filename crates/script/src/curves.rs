// SPDX-License-Identifier: GPL-3.0-only

//! The functions of `Math` that take tables and long sums. The runner reaches them through a pointer, so on the device
//! they are only in memory when a script uses one.

use crate::circle::{Side, circle};

/// The bits of a square root: those of a number, and one to round by.
const ROOT_BITS: u32 = 54;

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

/// The function with a number, by which `library/math.js` and `**` know it. Only 0 and 7 look at `y`.
pub fn curve(which: u8, x: f64, y: f64) -> f64 {
    let act = match which {
        0 => return libm::pow(x, y),
        1 => |x| circle(Side::Sine, x),
        2 => |x| circle(Side::Cosine, x),
        3 => |x| circle(Side::Tangent, x),
        4 => libm::asin,
        5 => libm::acos,
        6 => libm::atan,
        7 => return libm::atan2(x, y),
        // The sum ends beside `Math.E` here, and scripts compare the two.
        8 if x == 1.0 => return core::f64::consts::E,
        8 => libm::exp,
        9 => libm::log,
        10 => libm::log2,
        11 => libm::log10,
        12 => libm::expm1,
        13 => libm::log1p,
        // The number that a list of floats would hold.
        14 => return x as f32 as f64,
        15 => root,
        // A module of the host has these, and `Math` has not.
        16 => libm::cbrt,
        17 => libm::asinh,
        18 => libm::acosh,
        _ => libm::atanh,
    };
    act(x)
}
