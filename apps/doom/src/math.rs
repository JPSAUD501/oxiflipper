// SPDX-License-Identifier: GPL-3.0-only

//! Numbers with a point, without floats: the last 16 bits of an `i32` are what comes after it. One cell of a level is
//! [`ONE`].

pub const ONE: i32 = 1 << 16;

/// A part of a whole turn, which is 65,536 of them and goes round by itself. Zero looks to the right of the level, and
/// more is clockwise, as rows go down.
pub type Angle = u16;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// The middle of a cell.
    pub const fn middle(x: usize, y: usize) -> Self {
        Self::new((x as i32) * ONE + ONE / 2, (y as i32) * ONE + ONE / 2)
    }

    pub fn cell(self) -> (i32, i32) {
        (self.x >> 16, self.y >> 16)
    }

    pub fn to(self, other: Self) -> Self {
        Self::new(other.x - self.x, other.y - self.y)
    }

    pub fn plus(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    pub fn times(self, factor: i32) -> Self {
        Self::new(times(self.x, factor), times(self.y, factor))
    }

    pub fn length(self) -> i32 {
        let square = |side: i32| u64::from(side.unsigned_abs()).pow(2);
        (square(self.x) + square(self.y)).isqrt() as i32
    }

    /// How much of it goes this way, when `way` is one long.
    pub fn along(self, way: Self) -> i32 {
        times(self.x, way.x) + times(self.y, way.y)
    }

    /// A quarter of a turn to the right.
    pub fn turned(self) -> Self {
        Self::new(-self.y, self.x)
    }
}

pub fn times(one: i32, other: i32) -> i32 {
    ((i64::from(one) * i64::from(other)) >> 16) as i32
}

pub fn over(one: i32, other: i32) -> i32 {
    let other = if other == 0 { 1 } else { other };
    ((i64::from(one) << 16) / i64::from(other)).clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

/// A step of this length in this direction.
pub fn way(angle: Angle) -> Point {
    Point::new(sine(angle.wrapping_add(QUARTER)), sine(angle))
}

pub const QUARTER: Angle = 1 << 14;
const STEPS: usize = 64;

/// The first quarter. It is worked out as this is compiled, so the device never sees a float.
const SINES: [i32; STEPS + 1] = {
    let mut sines = [0; STEPS + 1];
    let mut at = 0;
    while at <= STEPS {
        let angle = core::f64::consts::FRAC_PI_2 * at as f64 / STEPS as f64;
        let (mut sum, mut term, mut power) = (angle, angle, 1.0);
        while power < 12.0 {
            term *= -angle * angle / ((2.0 * power) * (2.0 * power + 1.0));
            sum += term;
            power += 1.0;
        }
        sines[at] = (sum * ONE as f64 + 0.5) as i32;
        at += 1;
    }
    sines
};

pub fn sine(angle: Angle) -> i32 {
    let rest = angle % QUARTER;
    // The second and the fourth quarter go back.
    let rest = if angle & QUARTER == 0 { rest } else { QUARTER - rest };
    let (at, between) = (usize::from(rest >> 8), i32::from(rest & 0xff));
    let next = SINES[(at + 1).min(STEPS)];
    let size = SINES[at] + (next - SINES[at]) * between / 256;
    if angle & 0x8000 == 0 { size } else { -size }
}

/// How far something swings that comes back to the middle twice in each turn: from 0 to [`ONE`].
pub fn swing(angle: Angle) -> i32 {
    sine(angle).abs()
}

/// A few things in a row, with room for `ROOM`. What there is no room for is left out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Few<T, const ROOM: usize> {
    all: [T; ROOM],
    count: usize,
}

impl<T: Copy + Default, const ROOM: usize> Default for Few<T, ROOM> {
    fn default() -> Self {
        Self { all: [T::default(); ROOM], count: 0 }
    }
}

impl<T: Copy, const ROOM: usize> Few<T, ROOM> {
    pub fn push(&mut self, one: T) {
        if let Some(place) = self.all.get_mut(self.count) {
            *place = one;
            self.count += 1;
        }
    }

    /// The last one comes to the place of one that goes.
    pub fn retain(&mut self, stays: impl Fn(&T) -> bool) {
        let mut at = 0;
        while at < self.count {
            if stays(&self.all[at]) {
                at += 1;
            } else {
                self.count -= 1;
                self.all[at] = self.all[self.count];
            }
        }
    }
}

impl<T, const ROOM: usize> core::ops::Deref for Few<T, ROOM> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.all[..self.count]
    }
}

impl<T, const ROOM: usize> core::ops::DerefMut for Few<T, ROOM> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.all[..self.count]
    }
}
