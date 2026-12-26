// SPDX-License-Identifier: GPL-3.0-only

//! How the sensor is held, from what it feels. It follows the sensor fusion of Google Cardboard, Copyright 2019 Google
//! Inc., Apache License 2.0: a Kalman filter that turns with the rotation, and that the acceleration pulls back to
//! where up is.
//!
//! Where Cardboard finds out how the difference changes with each axis by trying a very small turn, which needs numbers
//! of 64 bits, here it is worked out, and 32 bits are enough.

use super::maths::Matrix;
use super::still::StillRotation;
use super::{Motion, Rotation, Vector};

/// In seconds. After a longer time the usual one counts, as nobody knows how it turned meanwhile.
const LONGEST: f32 = 0.04;
const USUAL: f32 = 0.01;
/// After this many steps their mean is the usual one.
const STEPS: u8 = 10;
/// How much of the mean each step leaves.
const SMOOTH_STEP: f32 = 0.95;

/// How little the acceleration is trusted: from the first when its length does not change to the last when it changes
/// by this many m/s2.
const TRUST: [f32; 2] = [0.75, 7.0];
const CHANGE: f32 = 0.15;

const DOUBT: Matrix = Matrix::diagonal(25.0);

#[derive(Clone, Debug)]
pub struct Tracker {
    held: Option<Held>,
    before: Option<u32>,
    step: f32,
    steps: u8,
    still: StillRotation,
    error: Vector,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    /// From the start to the sensor.
    rotation: Rotation,
    doubt: Matrix,
    length: f32,
    change: f32,
}

impl Tracker {
    pub const fn new() -> Self {
        Self { held: None, before: None, step: USUAL, steps: 0, still: StillRotation::new(), error: Vector::ZERO }
    }

    /// Takes what the sensor feels at this moment, in microseconds of a clock that may start again from zero, and gives
    /// how it is held since the start.
    pub fn add(&mut self, motion: Motion, now: u32) -> Rotation {
        let seconds = self.before.map(|before| now.wrapping_sub(before) as f32 * 1e-6);
        self.before = Some(now);
        // What is too near or too far to say anything to the smooth values.
        let smooth = seconds.filter(|seconds| *seconds > 0.001 && *seconds <= 1.0);

        self.still.accelerate(motion.acceleration, smooth);
        self.pull(motion.acceleration);

        if let Some(seconds) = seconds {
            if let Some(error) = self.still.turn(motion.rotation, smooth) {
                self.error = error;
            }
            let step = self.step(seconds);
            self.turn(motion.rotation - self.error, step);
        }
        self.held.map_or(Rotation::NONE, |held| held.rotation.inverse())
    }

    fn step(&mut self, seconds: f32) -> f32 {
        if seconds > LONGEST {
            return if self.steps >= STEPS { self.step } else { USUAL };
        }
        self.step = match self.steps {
            0 => seconds,
            _ => self.step * SMOOTH_STEP + seconds * (1.0 - SMOOTH_STEP),
        };
        self.steps = self.steps.saturating_add(1);
        seconds
    }

    fn turn(&mut self, rotation: Vector, seconds: f32) {
        let Some(held) = &mut self.held else { return };
        held.turn(Rotation::around(rotation * -seconds));
        held.doubt = held.doubt + Matrix::diagonal(seconds * seconds);
    }

    fn pull(&mut self, acceleration: Vector) {
        // Falling, it feels nothing.
        let Some(up) = acceleration.unit() else { return };
        let length = acceleration.length();
        let Some(held) = &mut self.held else {
            self.held = Some(Held::new(up, length));
            return;
        };
        held.change = f32::midpoint((length - held.length).abs(), held.change);
        held.length = length;
        let trust = (TRUST[0] + held.change / CHANGE * (TRUST[1] - TRUST[0])).min(TRUST[1]);

        let thought = held.rotation.turn(Vector::UP);
        let Some((difference, changes)) = difference(thought, up) else {
            *held = Held::new(up, length);
            return;
        };
        let across = held.doubt * changes.transposed();
        let Some(inverse) = (changes * across + Matrix::diagonal(trust * trust)).inverse() else { return };
        let gain = across * inverse;
        held.doubt = (Matrix::diagonal(1.0) - gain * changes) * held.doubt;
        held.turn(Rotation::around(gain * difference));
    }
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Held {
    fn new(up: Vector, length: f32) -> Self {
        Self { rotation: Rotation::between(Vector::UP, up), doubt: DOUBT, length, change: 0.0 }
    }

    fn turn(&mut self, turn: Rotation) {
        self.rotation = turn * self.rotation;
        let matrix = Matrix::from(turn);
        self.doubt = matrix * self.doubt * matrix.transposed();
    }
}

/// The turn from where up was thought to be to where it is, and how much each axis of a further turn takes away from
/// it. None when the two are opposite, as then every way is as short.
fn difference(thought: Vector, up: Vector) -> Option<(Vector, Matrix)> {
    let across = thought.cross(up);
    let (sine, cosine) = (across.length(), thought.dot(up));
    let (by, slope) = if sine > 0.01 {
        let angle = libm::atan2f(sine, cosine);
        (angle / sine, (angle * cosine - sine) / (sine * sine * sine))
    } else if cosine > 0.0 {
        // Where both are nothing divided by nothing, the first parts of their series.
        (1.0 + sine * sine / 6.0, -1.0 / 3.0)
    } else {
        return None;
    };
    let changes = (Matrix::diagonal(cosine) - Matrix::outer(thought, up)) * by - Matrix::outer(across, across) * slope;
    Some((across * by, changes))
}
