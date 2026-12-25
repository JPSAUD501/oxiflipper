// SPDX-License-Identifier: GPL-3.0-only

//! What the rotation says while nothing moves, learned while the sensor is used. It follows the bias estimator of
//! Google Cardboard, Copyright 2019 Google Inc., Apache License 2.0.

use super::Vector;

/// How many readings in a row have to be quiet.
const QUIET: u8 = 50;
/// How far a reading can be from the smooth ones and still be quiet, in m/s2 and in rad/s.
const QUIET_ACCELERATION: f32 = 0.5;
const QUIET_ROTATION: f32 = 0.03;
/// A rotation of more than this is no error of the sensor, in rad/s.
const MOST: f32 = 0.30;
/// How much has to be seen before it counts. One reading of almost no rotation is almost 1.
const ENOUGH: f32 = 25.0;
/// How much of the rotation the acceleration has to show too before it is taken for a real one.
const RATIO: f32 = 1.5;
/// What the noise of the acceleration looks like as a rotation, in rad/s. **Assumed**.
const NOISE: f32 = 0.005;

/// Follows the slow part of what comes in.
#[derive(Clone, Copy, Debug)]
struct Smooth {
    /// How slow, in seconds.
    time: f32,
    value: Option<Vector>,
}

impl Smooth {
    /// By the frequency of which half goes through, in Hz.
    const fn new(frequency: f32) -> Self {
        Self { time: 1.0 / (2.0 * core::f32::consts::PI * frequency), value: None }
    }

    /// None is the first time, or one that is too near to the one before or too far from it to say anything.
    fn add(&mut self, new: Vector, seconds: Option<f32>, weight: f32) -> Vector {
        let value = match (self.value, seconds) {
            (None, _) => new,
            (Some(old), None) => old,
            (Some(old), Some(seconds)) => old + (new - old) * self.part(seconds * weight),
        };
        self.value = Some(value);
        value
    }

    /// How much of a new value it takes over.
    fn part(&self, seconds: f32) -> f32 {
        seconds / (self.time + seconds)
    }

    fn value(&self) -> Vector {
        self.value.unwrap_or(Vector::ZERO)
    }
}

const WINDOW: usize = 5;

/// The last few values.
#[derive(Clone, Copy, Debug)]
struct Last {
    values: [Vector; WINDOW],
    count: usize,
}

impl Last {
    const NEW: Self = Self { values: [Vector::ZERO; WINDOW], count: 0 };

    fn add(&mut self, value: Vector) {
        self.values.rotate_left(1);
        self.values[WINDOW - 1] = value;
        self.count = (self.count + 1).min(WINDOW);
    }

    const fn is_full(&self) -> bool {
        self.count == WINDOW
    }

    /// The one with the middle length.
    fn middle(&self) -> Vector {
        let mut values = self.values;
        values.sort_unstable_by(|one, other| one.length().total_cmp(&other.length()));
        values[WINDOW / 2]
    }

    /// Before it is full, what is missing counts as nothing.
    fn mean(&self) -> Vector {
        self.values.iter().fold(Vector::ZERO, |sum, value| sum + *value) * (1.0 / WINDOW as f32)
    }
}

#[derive(Clone, Debug)]
pub(super) struct StillRotation {
    acceleration: Smooth,
    rotation: Smooth,
    error: Smooth,
    /// The rotation as the acceleration shows it, which sees every turn but the one around the pull of the Earth.
    seen: Smooth,
    /// It starts from nothing, and this is how much of it was seen since.
    seen_part: f32,
    quiet_acceleration: u8,
    quiet_rotation: u8,
    weight: f32,
    middle: Last,
    mean: Last,
    before: Vector,
}

impl StillRotation {
    pub(super) const fn new() -> Self {
        Self {
            acceleration: Smooth::new(1.0),
            rotation: Smooth::new(1.0),
            error: Smooth::new(0.15),
            seen: Smooth::new(0.15),
            seen_part: 0.0,
            quiet_acceleration: 0,
            quiet_rotation: 0,
            weight: 0.0,
            middle: Last::NEW,
            mean: Last::NEW,
            before: Vector::ZERO,
        }
    }

    /// The seconds since the last time, or None when they say nothing.
    pub(super) fn accelerate(&mut self, acceleration: Vector, seconds: Option<f32>) {
        let is_first = self.acceleration.value.is_none();
        let smooth = self.acceleration.add(acceleration, seconds, 1.0);
        count(&mut self.quiet_acceleration, (acceleration - smooth).length() < QUIET_ACCELERATION);
        if is_first {
            self.seen.add(Vector::ZERO, None, 1.0);
        }
        if is_first || self.quiet_acceleration < QUIET {
            return;
        }
        self.middle.add(smooth);
        if !self.middle.is_full() {
            self.mean.add(smooth);
            self.before = smooth;
            return;
        }
        self.mean.add(self.middle.middle());
        let mean = self.mean.mean();
        if let (Some(seconds), Some(from), Some(to)) = (seconds, self.before.unit(), mean.unit()) {
            // Turns this small are the cross product.
            self.seen.add(from.cross(to) * (1.0 / seconds), Some(seconds), 1.0);
            self.seen_part += (1.0 - self.seen_part) * self.seen.part(seconds);
        }
        self.before = mean;
    }

    /// Gives the error of the sensor when it is sure of it.
    pub(super) fn turn(&mut self, rotation: Vector, seconds: Option<f32>) -> Option<Vector> {
        let smooth = self.rotation.add(rotation, seconds, 1.0);
        count(&mut self.quiet_rotation, (rotation - smooth).length() < QUIET_ROTATION);
        if self.quiet_rotation < QUIET || self.quiet_acceleration < QUIET {
            self.weight = 0.0;
            return None;
        }
        let speed = rotation.length();
        if speed >= MOST {
            self.quiet_rotation = 0;
            return None;
        }
        let part = 1.0 - speed / MOST;
        let weight = part * part;
        let error = self.error.add(smooth, seconds, weight);
        self.weight += weight;
        let is_a_turn = {
            let down = self.before.unit().unwrap_or(Vector::ZERO);
            let across = error - down * error.dot(down);
            self.seen.value().length() * RATIO > (across.length() + NOISE) * self.seen_part
        };
        (self.weight > ENOUGH && !is_a_turn).then_some(error)
    }
}

fn count(quiet: &mut u8, is_quiet: bool) {
    *quiet = if is_quiet { quiet.saturating_add(1) } else { 0 };
}
