// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Vector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const UP: Self = Self { x: 0.0, y: 0.0, z: 1.0 };

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub fn length(self) -> f32 {
        libm::sqrtf(self.dot(self))
    }

    /// The same direction with a length of 1. None when there is no direction.
    pub fn unit(self) -> Option<Self> {
        let length = self.length();
        (length > 0.0 && length.is_finite()).then(|| self * (1.0 / length))
    }

    pub(super) const fn array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

impl From<[f32; 3]> for Vector {
    fn from([x, y, z]: [f32; 3]) -> Self {
        Self { x, y, z }
    }
}

impl Add for Vector {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self { x: self.x + other.x, y: self.y + other.y, z: self.z + other.z }
    }
}

impl Sub for Vector {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + -other
    }
}

impl Neg for Vector {
    type Output = Self;

    fn neg(self) -> Self {
        self * -1.0
    }
}

impl Mul<f32> for Vector {
    type Output = Self;

    fn mul(self, by: f32) -> Self {
        Self { x: self.x * by, y: self.y * by, z: self.z * by }
    }
}

/// A turn in space, as a quaternion with a length of 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rotation {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Rotation {
    pub const NONE: Self = Self { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    /// Around this direction, by its length in radians.
    pub fn around(vector: Vector) -> Self {
        let angle = vector.length();
        let half = angle / 2.0;
        // For so little, the sine is the angle, and the division would only add noise.
        let by = if angle < 1e-6 { 0.5 } else { libm::sinf(half) / angle };
        Self { x: vector.x * by, y: vector.y * by, z: vector.z * by, w: libm::cosf(half) }
    }

    /// The shortest one from a direction to another. Both have a length of 1.
    pub fn between(from: Vector, to: Vector) -> Self {
        let w = 1.0 + from.dot(to);
        if w > 1e-6 {
            let Vector { x, y, z } = from.cross(to);
            return Self { x, y, z, w }.normal();
        }
        // They are opposite, so any axis across them is as short.
        let across = if from.x.abs() < 0.5 { Vector { x: 1.0, y: 0.0, z: 0.0 } } else { Vector::UP };
        let Vector { x, y, z } = from.cross(across);
        Self { x, y, z, w: 0.0 }.normal()
    }

    pub fn inverse(self) -> Self {
        Self { x: -self.x, y: -self.y, z: -self.z, w: self.w }
    }

    pub fn turn(self, vector: Vector) -> Vector {
        let axis = Vector { x: self.x, y: self.y, z: self.z };
        let across = axis.cross(vector) * 2.0;
        vector + across * self.w + axis.cross(across)
    }

    pub(super) fn normal(self) -> Self {
        let Self { x, y, z, w } = self;
        let length = libm::sqrtf(x * x + y * y + z * z + w * w);
        if length > 0.0 && length.is_finite() {
            Self { x: x / length, y: y / length, z: z / length, w: w / length }
        } else {
            Self::NONE
        }
    }
}

/// First the second one, and then the first one.
impl Mul for Rotation {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self {
            x: self.w * other.x + self.x * other.w + self.y * other.z - self.z * other.y,
            y: self.w * other.y - self.x * other.z + self.y * other.w + self.z * other.x,
            z: self.w * other.z + self.x * other.y - self.y * other.x + self.z * other.w,
            w: self.w * other.w - self.x * other.x - self.y * other.y - self.z * other.z,
        }
        .normal()
    }
}

/// Nine numbers, by row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Matrix([[f32; 3]; 3]);

impl Matrix {
    pub(super) const fn diagonal(value: f32) -> Self {
        Self([[value, 0.0, 0.0], [0.0, value, 0.0], [0.0, 0.0, value]])
    }

    fn of(each: impl Fn(usize, usize) -> f32) -> Self {
        Self([0, 1, 2].map(|row| [0, 1, 2].map(|column| each(row, column))))
    }

    /// The first across the second.
    pub(super) fn outer(first: Vector, second: Vector) -> Self {
        let (first, second) = (first.array(), second.array());
        Self::of(|row, column| first[row] * second[column])
    }

    pub(super) fn transposed(self) -> Self {
        Self::of(|row, column| self.0[column][row])
    }

    /// None when it has no inverse.
    pub(super) fn inverse(self) -> Option<Self> {
        let [first, second, third] = self.0.map(Vector::from);
        let columns = [second.cross(third), third.cross(first), first.cross(second)];
        let determinant = first.dot(columns[0]);
        if determinant == 0.0 || !determinant.is_finite() {
            return None;
        }
        let columns = columns.map(Vector::array);
        Some(Self::of(|row, column| columns[column][row] / determinant))
    }
}

impl From<Rotation> for Matrix {
    fn from(rotation: Rotation) -> Self {
        let [x, y, z] =
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|axis| rotation.turn(Vector::from(axis)).array());
        Self([x, y, z]).transposed()
    }
}

impl Add for Matrix {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::of(|row, column| self.0[row][column] + other.0[row][column])
    }
}

impl Sub for Matrix {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + other * -1.0
    }
}

impl Mul for Matrix {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::of(|row, column| (0..3).map(|at| self.0[row][at] * other.0[at][column]).sum())
    }
}

impl Mul<f32> for Matrix {
    type Output = Self;

    fn mul(self, by: f32) -> Self {
        Self::of(|row, column| self.0[row][column] * by)
    }
}

impl Mul<Vector> for Matrix {
    type Output = Vector;

    fn mul(self, vector: Vector) -> Vector {
        Vector::from(self.0.map(|row| Vector::from(row).dot(vector)))
    }
}
