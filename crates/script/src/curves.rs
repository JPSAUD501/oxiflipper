// SPDX-License-Identifier: GPL-3.0-only

//! The functions of `Math` that take tables and long sums. The runner reaches them through a pointer, so on the device
//! they are only in memory when a script uses one.

use crate::circle::{Side, circle};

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
        _ => return x as f32 as f64,
    };
    act(x)
}
