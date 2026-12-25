// SPDX-License-Identifier: GPL-3.0-only

//! The pointer of Momentum's Air Mouse, by ginkage, Apache License 2.0.

use core::f32::consts::{PI, TAU};

use super::{Motion, Rotation, Tracker, Vector};

/// How many steps of the mouse a radian is: 45 degrees are 1024.
const SPEED: f32 = 1024.0 / (PI / 4.0);
/// A move of fewer steps than this is damped, and more the smaller it is, so that a hand that shakes stays in place.
const SHAKE: f32 = 16.0;

/// Turns the sensor into the steps of a mouse.
#[derive(Clone, Debug)]
pub struct AirMouse {
    tracker: Tracker,
    /// What the sensor says when nothing turns.
    still: Vector,
    /// Where it points: to the left, and up.
    at: Option<[f32; 2]>,
    /// What was not sent yet, in radians.
    rest: [f32; 2],
}

impl AirMouse {
    /// Without a calibration, `still` is zero, and the pointer drifts until the tracker learned it.
    pub const fn new(still: Vector) -> Self {
        Self { tracker: Tracker::new(), still, at: None, rest: [0.0; 2] }
    }

    /// Takes what the sensor feels at this moment, in microseconds, and gives how far the pointer goes: to the right,
    /// and down.
    pub fn add(&mut self, motion: Motion, now: u32) -> (i8, i8) {
        let motion = Motion { rotation: motion.rotation - self.still, ..motion };
        let held = self.tracker.add(motion, now);
        let to = angles(held);
        if let Some(from) = self.at {
            let steady = [0, 1].map(|axis| steady(from[axis], to[axis]));
            for axis in [0, 1] {
                self.rest[axis] += around(from[axis] - steady[axis]);
            }
            self.at = Some(steady);
        } else {
            self.at = Some(to);
        }
        self.send()
    }

    fn send(&mut self) -> (i8, i8) {
        let steps = self.rest.map(|rest| rest * SPEED);
        // Both are made smaller by the same, so that a fast move keeps its direction.
        let most = steps[0].abs().max(steps[1].abs()).max(127.0);
        let sent = steps.map(|step| libm::floorf(step * (127.0 / most) + 0.5));
        for (rest, sent) in self.rest.iter_mut().zip(sent) {
            *rest -= sent / SPEED;
        }
        (sent[0] as i8, sent[1] as i8)
    }
}

/// How far to the left and how far up it points, in radians.
fn angles(Rotation { x, y, z, w }: Rotation) -> [f32; 2] {
    let left = libm::atan2f(2.0 * (w * z - x * y), 1.0 - 2.0 * (x * x + z * z));
    let up = libm::asinf((2.0 * (w * x + y * z)).clamp(-1.0, 1.0));
    [left, up]
}

/// The same angle, at most half a turn away from zero.
fn around(angle: f32) -> f32 {
    if angle > PI {
        angle - TAU
    } else if angle < -PI {
        angle + TAU
    } else {
        angle
    }
}

fn steady(from: f32, to: f32) -> f32 {
    let back = around(from - to);
    let part = back.abs() * SPEED / SHAKE;
    to + back * (1.0 - part * part * part).max(0.0)
}
