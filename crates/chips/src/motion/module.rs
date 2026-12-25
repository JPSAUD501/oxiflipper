// SPDX-License-Identifier: GPL-3.0-only

//! The pointer of Momentum's VGM Air Mouse. The filter is the one of Sebastian Madgwick, as in the MadgwickAHRS library
//! of Arduino.

use super::{Motion, Rotation, Vector};

/// The seconds from one sample to the next.
const STEP: f32 = 0.001;
/// How much the acceleration corrects the rotation, in rad/s.
const CORRECTION: f32 = 0.08;

/// How many steps of the mouse a degree is.
const SPEED: f32 = 30.0;
/// How many steps of the wheel a degree is, each time.
const WHEEL: f32 = 0.25;
/// The wheel turns every 50 ms.
const WHEEL_EVERY: u8 = 50;
/// A fast move goes a little further than a slow one.
const CURVE: f32 = 1.1;
/// Beyond this many degrees up or down, to the side means nothing.
const STEEPEST: f32 = 75.0;

/// How often the computer is told, which is as much as the link takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reports {
    /// 200 times a second.
    Usb,
    /// 30 times a second.
    Bluetooth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moved {
    /// To the right, and down.
    Pointer(i8, i8),
    /// Up.
    Wheel(i8),
}

/// Turns the sensor of the module into the steps and the wheel of a mouse.
#[derive(Clone, Debug)]
pub struct ModuleMouse {
    every: u8,
    held: Option<Rotation>,
    /// To the left, and up, in degrees.
    at: Option<[f32; 2]>,
    rest: [f32; 2],
    samples: u8,
    /// How far up it pointed when the wheel was taken.
    wheel: Option<f32>,
}

impl ModuleMouse {
    pub const fn new(reports: Reports) -> Self {
        let every = match reports {
            Reports::Usb => 5,
            Reports::Bluetooth => 33,
        };
        Self { every, held: None, at: None, rest: [0.0; 2], samples: 0, wheel: None }
    }

    /// While the wheel is held, to point up or down turns it, and the pointer stays.
    pub fn hold_wheel(&mut self, is_held: bool) {
        self.wheel = is_held.then(|| self.at.map_or(0.0, |[_, up]| up));
    }

    /// Takes one sample, a millisecond after the last one.
    pub fn add(&mut self, motion: &Motion) -> Option<Moved> {
        let held = match self.held {
            Some(held) => turned(held, motion),
            // It starts as it is held, and not flat.
            None => motion.acceleration.unit().map_or(Rotation::NONE, |up| Rotation::between(up, Vector::UP)),
        };
        self.held = Some(held);
        let Some(to) = angles(held) else {
            // When it comes back it goes on from there.
            self.at = None;
            return None;
        };
        let from = self.at.replace(to).unwrap_or(to);
        self.samples += 1;

        if let Some(start) = self.wheel {
            if self.samples < WHEEL_EVERY {
                return None;
            }
            self.samples = 0;
            return Some(Moved::Wheel((-around(start - to[1]) * WHEEL).clamp(-127.0, 127.0) as i8));
        }

        for axis in [0, 1] {
            self.rest[axis] += around(from[axis] - to[axis]) * SPEED;
        }
        if self.samples < self.every {
            return None;
        }
        self.samples = 0;
        let steps = self.rest.map(|rest| rest.clamp(-127.0, 127.0));
        for (rest, step) in self.rest.iter_mut().zip(steps) {
            *rest -= libm::truncf(step);
        }
        let [right, down] = steps.map(curved);
        Some(Moved::Pointer(right, down))
    }
}

fn curved(step: f32) -> i8 {
    (libm::copysignf(libm::powf(step.abs() / 127.0, CURVE) * 127.0, step)) as i8
}

/// How far to the left and how far up it points, in degrees. None when it points almost straight up or down.
fn angles(Rotation { x, y, z, w }: Rotation) -> Option<[f32; 2]> {
    let left = libm::atan2f(x * y + w * z, 0.5 - y * y - z * z).to_degrees();
    let up = libm::asinf((2.0 * (x * z - w * y)).clamp(-1.0, 1.0)).to_degrees();
    (up.abs() <= STEEPEST).then_some([left, up])
}

/// The same angle, at most half a turn away from zero.
fn around(angle: f32) -> f32 {
    if angle > 180.0 {
        angle - 360.0
    } else if angle < -180.0 {
        angle + 360.0
    } else {
        angle
    }
}

fn turned(held: Rotation, motion: &Motion) -> Rotation {
    let Rotation { x, y, z, w } = held;
    let Vector { x: gx, y: gy, z: gz } = motion.rotation * 0.5;
    // How fast each number changes with the rotation.
    let mut change =
        [-x * gx - y * gy - z * gz, w * gx + y * gz - z * gy, w * gy - x * gz + z * gx, w * gz + x * gy - y * gx];
    if let Some(up) = motion.acceleration.unit() {
        // Where up should be, less where it is felt.
        let off = Vector {
            x: 2.0 * (x * z - w * y) - up.x,
            y: 2.0 * (w * x + y * z) - up.y,
            z: 1.0 - 2.0 * (x * x + y * y) - up.z,
        };
        // The way in which that grows the fastest.
        let slope = [
            y * -2.0 * off.x + x * 2.0 * off.y,
            z * 2.0 * off.x + w * 2.0 * off.y - x * 4.0 * off.z,
            w * -2.0 * off.x + z * 2.0 * off.y - y * 4.0 * off.z,
            x * 2.0 * off.x + y * 2.0 * off.y,
        ];
        let length = libm::sqrtf(slope.iter().map(|part| part * part).sum());
        if length > 0.0 {
            for (change, slope) in change.iter_mut().zip(slope) {
                *change -= slope * (CORRECTION / length);
            }
        }
    }
    let [dw, dx, dy, dz] = change.map(|change| change * STEP);
    Rotation { x: x + dx, y: y + dy, z: z + dz, w: w + dw }.normal()
}
