// SPDX-License-Identifier: GPL-3.0-only

//! The sine, the cosine and the tangent. An angle becomes a part of a quarter of the circle with whole numbers, which is one
//! way for a small angle and for one that goes around 10^300 times. The usual ways are two, and four times as large.
//!
//! The polynomials are those of `k_sin.c`, `k_cos.c` and `k_tan.c` in FreeBSD:
//!
//! Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//!
//! Developed at SunSoft, a Sun Microsystems, Inc. business.
//! Permission to use, copy, modify, and distribute this software is freely granted, provided that this notice is preserved.

use core::f64::consts::FRAC_PI_4;

/// 2/pi, after 64 bits of nothing. No number needs more of it.
const TWO_OVER_PI: [u32; 40] = [
    0,
    0,
    0xa2f9_836e,
    0x4e44_1529,
    0xfc27_57d1,
    0xf534_ddc0,
    0xdb62_9599,
    0x3c43_9041,
    0xfe51_63ab,
    0xdebb_c561,
    0xb724_6e3a,
    0x424d_d2e0,
    0x0649_2eea,
    0x09d1_921c,
    0xfe1d_eb1c,
    0xb129_a73e,
    0xe882_35f5,
    0x2ebb_4484,
    0xe99c_7026,
    0xb45f_7e41,
    0x3991_d639,
    0x8353_39f4,
    0x9c84_5f8b,
    0xbdf9_283b,
    0x1ff8_97ff,
    0xde05_980f,
    0xef2f_118b,
    0x5a0a_6d1f,
    0x6d36_7ecf,
    0x27cb_09b7,
    0x4f46_3f66,
    0x9e5f_ea2d,
    0x7527_bac7,
    0xebe5_f17b,
    0x3d07_39f7,
    0x8a52_92ea,
    0x6bfb_5fb1,
    0x1f8d_5d08,
    0x5603_3046,
    0xfc7b_6bab,
];
/// The words of it that count for one angle.
const WORDS: usize = 6;
/// pi/2, with one bit before the point.
const HALF_PI: [u64; 2] = [0xc90f_daa2_2168_c234, 0xc4c6_628b_80dc_1cd1];

const SINE: [f64; 6] = [
    -0.16666666666666632,
    0.00833333333332249,
    -0.0001984126982985795,
    2.7557313707070068e-6,
    -2.5050760253406863e-8,
    1.58969099521155e-10,
];
const COSINE: [f64; 6] = [
    0.0416666666666666,
    -0.001388888888887411,
    2.480158728947673e-5,
    -2.7557314351390663e-7,
    2.087572321298175e-9,
    -1.1359647557788195e-11,
];
const TANGENT: [f64; 13] = [
    0.3333333333333341,
    0.13333333333320124,
    0.05396825397622605,
    0.021869488294859542,
    0.0088632398235993,
    0.0035920791075913124,
    0.0014562094543252903,
    0.0005880412408202641,
    0.0002464631348184699,
    7.817944429395571e-5,
    7.140724913826082e-5,
    -1.8558637485527546e-5,
    2.590730518636337e-5,
];

/// Which of the three.
#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Sine,
    Cosine,
    Tangent,
}

pub fn circle(side: Side, angle: f64) -> f64 {
    if !angle.is_finite() {
        return f64::NAN;
    }
    let (quarter, near, rest) = if angle.abs() < FRAC_PI_4 { (0, angle, 0.0) } else { quarters(angle) };
    match side {
        Side::Tangent => tangent(near, rest, quarter & 1 == 1),
        _ => {
            let quarter = if side == Side::Cosine { quarter + 1 } else { quarter };
            let size = if quarter & 1 == 0 { sine(near, rest) } else { cosine(near, rest) };
            if quarter & 2 == 0 { size } else { -size }
        }
    }
}

/// How many quarters of the circle are in an angle, of which the last two bits are right, and what it is more or less than
/// those: a number, and what is too small for it.
fn quarters(angle: f64) -> (u32, f64, f64) {
    let bits = angle.to_bits();
    let digits = bits & ((1 << 52) - 1) | 1 << 52;
    // The angle is `digits` times 2^(power - 62). What is before these bits of 2/pi makes whole circles.
    let power = (bits >> 52 & 0x7ff) as usize - 1013;
    let (word, shift) = (power / 32, power % 32);
    // The product in quarters, with two bits before the point. The last word is the highest one.
    let mut product = [0u32; WORDS];
    for half in 0..2 {
        let by = digits >> (32 * half) & 0xffff_ffff;
        let mut carry = 0;
        for index in 0..WORDS - half {
            let at = word + WORDS - 1 - index;
            let pair = (TWO_OVER_PI[at] as u64) << 32 | TWO_OVER_PI[at + 1] as u64;
            let sum = (pair << shift >> 32) * by + product[index + half] as u64 + carry;
            product[index + half] = sum as u32;
            carry = sum >> 32;
        }
    }
    let [_, _, a, b, c, d] = product.map(|word| word as u128);
    let all = d << 96 | c << 64 | b << 32 | a;
    let quarter = ((all >> 126) as u32).wrapping_add((all >> 125) as u32 & 1);
    // From here on it is a part of a quarter, up to a half of one in each direction.
    let part = (all << 2) as i128;
    let size = part.unsigned_abs();
    let lead = size.leading_zeros();
    // An angle comes no nearer to a quarter than 2^-61, so this has all the digits of a number, and some more.
    let size = size.wrapping_shl(lead);
    let widen = |one: usize, other: u64| (size >> (64 * one)) as u64 as u128 * other as u128;
    let [high, low] = HALF_PI;
    let result = widen(1, high) + (widen(1, low) >> 64) + (widen(0, high) >> 64);
    let top = (result >> 64) as u64;
    let near = (top >> 11) as f64 * two_to(-52 - lead as i32);
    let rest = (top << 53 | result as u64 >> 11) as f64 * two_to(-116 - lead as i32);
    let quarter = if angle < 0.0 { quarter.wrapping_neg() } else { quarter };
    if (part < 0) == (angle < 0.0) { (quarter, near, rest) } else { (quarter, -near, -rest) }
}

fn two_to(power: i32) -> f64 {
    f64::from_bits(((1023 + power) as u64) << 52)
}

fn polynomial(square: f64, parts: &[f64]) -> f64 {
    parts.iter().rev().fold(0.0, |sum, part| sum * square + part)
}

fn sine(near: f64, rest: f64) -> f64 {
    let square = near * near;
    let cube = square * near;
    let more = polynomial(square, &SINE[1..]);
    near - ((square * (0.5 * rest - cube * more) - rest) - cube * SINE[0])
}

fn cosine(near: f64, rest: f64) -> f64 {
    let square = near * near;
    let half = 0.5 * square;
    let most = 1.0 - half;
    most + (((1.0 - most) - half) + (square * square * polynomial(square, &COSINE) - near * rest))
}

/// The tangent, or for an odd quarter -1 divided by it.
fn tangent(near: f64, rest: f64, is_odd: bool) -> f64 {
    /// What pi/4 has after the digits of a number.
    const MORE: f64 = 3.061616997868383e-17;
    if near == 0.0 {
        return near;
    }
    let is_large = near.abs() >= 0.6744;
    let (near, rest, sign) = if is_large {
        let sign = 1.0f64.copysign(near);
        ((FRAC_PI_4 - near.abs()) + (MORE - rest * sign), 0.0, sign)
    } else {
        (near, rest, 1.0)
    };
    let square = near * near;
    let cube = square * near;
    let more = rest + square * (cube * polynomial(square, &TANGENT[1..]) + rest) + cube * TANGENT[0];
    let all = near + more;
    if is_large {
        let side = if is_odd { -1.0 } else { 1.0 };
        return sign * (side - 2.0 * (near + (more - all * all / (all + side))));
    }
    if !is_odd {
        return all;
    }
    // One division would be off by two of the last digits. A number with half of its digits is multiplied without a loss.
    let short = |number: f64| f64::from_bits(number.to_bits() >> 32 << 32);
    let result = -1.0 / all;
    let (first, begin) = (short(all), short(result));
    begin + result * (1.0 + begin * first + begin * (more - (first - near)))
}
