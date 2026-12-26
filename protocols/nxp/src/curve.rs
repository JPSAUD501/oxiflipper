// SPDX-License-Identifier: GPL-3.0-only

//! The curve secp128r1, as SEC 2 of the SECG has it: y² = x³ - 3x + b. Checking a signature on it is all there is.

use crate::field::{Number, ONE, Prime, ZERO, bit, number};

/// The coordinates are below this one, 2^128 - 2^97 - 1.
const FIELD: Prime = Prime {
    value: number(0xFFFFFFFD_FFFFFFFF_FFFFFFFF_FFFFFFFF),
    inverse: 1,
    square: number(0x00000024_00000004_00000008_00000011),
};

/// So many points there are, and what a point is multiplied with is below it.
const ORDER: Prime = Prime {
    value: number(0xFFFFFFFE_00000000_75A30D1B_9038A115),
    inverse: 0x26A959C3,
    square: number(0x71875047_CDD81516_26BC6448_FADE9BED),
};

const GENERATOR: Point = Point::new(0x161FF752_8B899B2D_0C28607C_A52C5B86, 0xCF5AC839_5BAFEB13_C02DA292_DDED7A83);

/// A point of the curve, as it is written.
pub struct Point {
    x: Number,
    y: Number,
}

impl Point {
    pub const fn new(x: u128, y: u128) -> Self {
        Self { x: number(x), y: number(y) }
    }

    fn enter(&self) -> Drawn {
        let [x, y, z] = [&self.x, &self.y, &ONE].map(|number| FIELD.enter(number));
        Drawn { x, y, z }
    }
}

/// The same while it is worked with: x is over z², and y over z³. A z of zero is the point that adds nothing.
#[derive(Clone, Copy)]
struct Drawn {
    x: Number,
    y: Number,
    z: Number,
}

impl Drawn {
    const NOTHING: Self = Self { x: ZERO, y: ZERO, z: ZERO };

    /// The formulas "dbl-2001-b" of the Explicit-Formulas Database, for curves with -3.
    fn twice(&self) -> Self {
        let Self { x, y, z } = self;
        let double = |number: &Number| FIELD.add(number, number);
        let delta = FIELD.multiply(z, z);
        let gamma = FIELD.multiply(y, y);
        let four_beta = double(&double(&FIELD.multiply(x, &gamma)));
        let third = FIELD.multiply(&FIELD.subtract(x, &delta), &FIELD.add(x, &delta));
        let alpha = FIELD.add(&double(&third), &third);
        let new_x = FIELD.subtract(&FIELD.multiply(&alpha, &alpha), &double(&four_beta));
        let eight = double(&double(&double(&FIELD.multiply(&gamma, &gamma))));
        let new_y = FIELD.subtract(&FIELD.multiply(&alpha, &FIELD.subtract(&four_beta, &new_x)), &eight);
        Self { x: new_x, y: new_y, z: double(&FIELD.multiply(y, z)) }
    }

    /// The formulas "add-1998-cmo-2" of the same place.
    fn plus(&self, other: &Self) -> Self {
        if self.z == ZERO {
            return *other;
        }
        if other.z == ZERO {
            return *self;
        }
        let [squared, squared_too] = [self, other].map(|point| FIELD.multiply(&point.z, &point.z));
        let u = FIELD.multiply(&self.x, &squared_too);
        let s = FIELD.multiply(&self.y, &FIELD.multiply(&other.z, &squared_too));
        let h = FIELD.subtract(&FIELD.multiply(&other.x, &squared), &u);
        let r = FIELD.subtract(&FIELD.multiply(&other.y, &FIELD.multiply(&self.z, &squared)), &s);
        if h == ZERO {
            return if r == ZERO { self.twice() } else { Self::NOTHING };
        }
        let h_squared = FIELD.multiply(&h, &h);
        let h_cubed = FIELD.multiply(&h, &h_squared);
        let v = FIELD.multiply(&u, &h_squared);
        let new_x = FIELD.subtract(&FIELD.multiply(&r, &r), &FIELD.add(&h_cubed, &FIELD.add(&v, &v)));
        let new_y = FIELD.multiply(&r, &FIELD.subtract(&v, &new_x));
        Self {
            x: new_x,
            y: FIELD.subtract(&new_y, &FIELD.multiply(&s, &h_cubed)),
            z: FIELD.multiply(&FIELD.multiply(&self.z, &other.z), &h),
        }
    }
}

/// The search for the point of a signature, which is right when that point has the r of the signature.
pub struct Search {
    r: Number,
    /// How often the generator and the key are in the point.
    factors: [Number; 2],
    /// The generator, the key, and both together.
    points: [Drawn; 3],
    sum: Drawn,
    /// The bits of the factors that are still to come.
    left: usize,
}

impl Search {
    /// For whoever has this key and signed the message, which is a number below the order. None is for numbers that no
    /// signature has.
    pub fn new(key: &Point, message: &Number, r: &Number, s: &Number) -> Option<Self> {
        // A coordinate is below both primes, and that of the field is the lower one, so no larger r is of any point.
        if *r == ZERO || *s == ZERO || !FIELD.is_below(r) || !ORDER.is_below(s) {
            return None;
        }
        let inverse = ORDER.invert(&ORDER.enter(s));
        let factors = [message, r].map(|factor| ORDER.multiply(factor, &inverse));
        let (generator, key) = (GENERATOR.enter(), key.enter());
        let both = generator.plus(&key);
        Some(Self { r: *r, factors, points: [generator, key, both], sum: Drawn::NOTHING, left: 128 })
    }

    /// Goes on for so many bits, and says whether the signature is right once it knows.
    pub fn go_on(&mut self, bits: usize) -> Option<bool> {
        let [generator, key, both] = &self.points;
        for at in (0..self.left).rev().take(bits) {
            self.sum = self.sum.twice();
            let next = match self.factors.each_ref().map(|factor| bit(factor, at)) {
                [true, true] => both,
                [true, false] => generator,
                [false, true] => key,
                [false, false] => continue,
            };
            self.sum = self.sum.plus(next);
        }
        self.left = self.left.saturating_sub(bits);
        (self.left == 0).then(|| {
            let squared = FIELD.multiply(&self.sum.z, &self.sum.z);
            self.sum.z != ZERO && self.sum.x == FIELD.multiply(&FIELD.enter(&self.r), &squared)
        })
    }
}
