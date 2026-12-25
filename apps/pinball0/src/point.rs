// SPDX-License-Identifier: GPL-3.0-only

//! Places and ways, with the few functions that they need. `core` has none of them, and the usual ones work with 64
//! bits, which the chip does not.

use core::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use core::ops::{Add, AddAssign, Mul, Neg, Sub};

/// A place, or a way to go, as on the display: y grows downwards.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// One long, at this angle from the right, against the clock.
    pub fn at_angle(radians: f32) -> Self {
        Self::new(sine(radians + FRAC_PI_2), -sine(radians))
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// As long, and a quarter against the clock from here: to the left of who goes this way.
    pub fn to_left(self) -> Self {
        Self::new(self.y, -self.x)
    }

    pub fn length(self) -> f32 {
        root(self.dot(self))
    }

    /// The same way, one long. None is that it goes nowhere.
    pub fn way(self) -> Option<Self> {
        let length = self.length();
        (length > 0.0).then(|| self * (1.0 / length))
    }

    /// The place closest to this one on a line from `start` to `end`.
    pub fn closest(self, start: Self, end: Self) -> Self {
        let along = end - start;
        let square = along.dot(along);
        if square > 0.0 { start + along * ((self - start).dot(along) / square).clamp(0.0, 1.0) } else { start }
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl AddAssign for Point {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Neg for Point {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

impl Mul<f32> for Point {
    type Output = Self;

    fn mul(self, times: f32) -> Self {
        Self::new(self.x * times, self.y * times)
    }
}

/// The square root, after Newton. The first guess halves the exponent, and is wrong by a few in a hundred. Each step
/// after it doubles the digits that are right.
pub fn root(square: f32) -> f32 {
    if square <= 0.0 {
        return 0.0;
    }
    let guess = f32::from_bits((square.to_bits() >> 1) + (1.0_f32.to_bits() >> 1));
    (0..3).fold(guess, |root, _| 0.5 * (root + square / root))
}

fn sine(radians: f32) -> f32 {
    // Whole quarters, and at most half of one more.
    let quarters = radians / FRAC_PI_2;
    let quarters = (quarters + if quarters < 0.0 { -0.5 } else { 0.5 }) as i32;
    let rest = radians - quarters as f32 * FRAC_PI_2;
    debug_assert!(rest.abs() < FRAC_PI_4 + 0.01, "it was too far around to know where it ends");
    let square = rest * rest;
    // The first terms of Taylor. What is left out is under a millionth.
    let value = if quarters % 2 == 0 {
        rest * (1.0 - square / 6.0 * (1.0 - square / 20.0 * (1.0 - square / 42.0)))
    } else {
        1.0 - square / 2.0 * (1.0 - square / 12.0 * (1.0 - square / 30.0 * (1.0 - square / 56.0)))
    };
    if quarters & 2 == 0 { value } else { -value }
}
