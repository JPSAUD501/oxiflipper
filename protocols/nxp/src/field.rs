// SPDX-License-Identifier: GPL-3.0-only

//! Numbers of 128 bits, and their arithmetic below a prime. Nothing here is secret, so the time may say what they are.

/// The lowest 32 bits come first.
pub type Number = [u32; 4];

pub const ZERO: Number = [0; 4];
pub const ONE: Number = [1, 0, 0, 0];

pub const fn number(value: u128) -> Number {
    [value as u32, (value >> 32) as u32, (value >> 64) as u32, (value >> 96) as u32]
}

/// A prime with its highest bit set. While it is worked with, each number is 2^128 times what it stands for, as
/// Montgomery does it, so no division is needed.
pub struct Prime {
    pub value: Number,
    /// What a number is multiplied with to find how many primes make its lowest 32 bits zero: -1 over the prime, below
    /// 2^32.
    pub inverse: u32,
    /// 2^256 below the prime.
    pub square: Number,
}

/// `all + left * right + carry`, which always fits in two halves: the lower one, and the next carry.
const fn step(all: u32, left: u32, right: u32, carry: u32) -> (u32, u32) {
    let all = left as u64 * right as u64 + all as u64 + carry as u64;
    (all as u32, (all >> 32) as u32)
}

impl Prime {
    pub fn is_below(&self, number: &Number) -> bool {
        less(number, &self.value).1
    }

    /// Takes the prime away once, when the number has it.
    fn fit(&self, number: Number, is_over: bool) -> Number {
        match less(&number, &self.value) {
            (_, true) if !is_over => number,
            (rest, _) => rest,
        }
    }

    pub fn add(&self, left: &Number, right: &Number) -> Number {
        let ([a, b, c, d], [p, q, r, s]) = (*left, *right);
        let (a, carry) = step(a, p, 1, 0);
        let (b, carry) = step(b, q, 1, carry);
        let (c, carry) = step(c, r, 1, carry);
        let (d, carry) = step(d, s, 1, carry);
        self.fit([a, b, c, d], carry != 0)
    }

    pub fn subtract(&self, left: &Number, right: &Number) -> Number {
        match less(left, right) {
            (rest, false) => rest,
            // It went round below zero, and the prime brings it back: adding it is taking away what 2^128 has more.
            (rest, true) => less(&rest, &less(&ZERO, &self.value).0).0,
        }
    }

    /// Written out, because a loop takes the chip more than twice as long.
    pub fn multiply(&self, left: &Number, right: &Number) -> Number {
        let ([a, b, c, d], [p, q, r, s]) = (*left, self.value);
        let ([mut w, mut x, mut y, mut z], mut high) = (ZERO, 0);
        for digit in *right {
            let (first, carry) = step(w, a, digit, 0);
            let (second, carry) = step(x, b, digit, carry);
            let (third, carry) = step(y, c, digit, carry);
            let (fourth, carry) = step(z, d, digit, carry);
            let top = u64::from(high) + u64::from(carry);
            let factor = first.wrapping_mul(self.inverse);
            let (_, mut carry) = step(first, factor, p, 0);
            (w, carry) = step(second, factor, q, carry);
            (x, carry) = step(third, factor, r, carry);
            (y, carry) = step(fourth, factor, s, carry);
            let top = top + u64::from(carry);
            (z, high) = (top as u32, (top >> 32) as u32);
        }
        self.fit([w, x, y, z], high != 0)
    }

    /// Into the form that [`Self::multiply`] wants. One that has it, times one that has not, gives one without it.
    pub fn enter(&self, number: &Number) -> Number {
        self.multiply(number, &self.square)
    }

    /// One over this number, which is not zero: by Fermat, the number raised to the prime less two.
    pub fn invert(&self, number: &Number) -> Number {
        let power = less(&self.value, &[2, 0, 0, 0]).0;
        // The highest bit of it is set, so the number is there once already.
        (0..127).rev().fold(*number, |all, at| {
            let all = self.multiply(&all, &all);
            if bit(&power, at) { self.multiply(&all, number) } else { all }
        })
    }
}

/// The difference, and whether it went below zero.
fn less(left: &Number, right: &Number) -> (Number, bool) {
    let ([a, b, c, d], [p, q, r, s]) = (*left, *right);
    let one = |left: u32, right: u32, is_under: bool| {
        let rest = i64::from(left) - i64::from(right) - i64::from(is_under);
        (rest as u32, rest < 0)
    };
    let (a, is_under) = one(a, p, false);
    let (b, is_under) = one(b, q, is_under);
    let (c, is_under) = one(c, r, is_under);
    let (d, is_under) = one(d, s, is_under);
    ([a, b, c, d], is_under)
}

/// One of the 128 bits, where 0 is the lowest.
pub const fn bit(number: &Number, at: usize) -> bool {
    number[at / 32 % 4] >> (at % 32) & 1 != 0
}
