// SPDX-License-Identifier: GPL-3.0-only

//! Sensors that feel how they are turned, and a pointer that follows the hand.
//!
//! - [`Imu`] finds and reads a BMI160, an LSM6DS3TR-C or an LSM6DSO on I2C, [`Calibration`] learns what it says when
//!   nothing moves, and [`AirMouse`] turns it into the steps of a mouse. This is what Momentum's Air Mouse does.
//! - [`Icm42688p`] reads the sensor of the Video Game Module, on SPI, and [`ModuleMouse`] turns it into the steps and
//!   the wheel of a mouse. This is what Momentum's VGM Air Mouse does.
//!
//! The registers are from the drivers that the makers publish (Bosch Sensortec for the BMI160, STMicroelectronics for
//! the LSM6DS) and from the driver of the module in Momentum. Every acceleration here is in m/s2 and every rotation in
//! rad/s, whichever sensor it comes from.

mod calibration;
mod icm42688p;
mod imu;
mod maths;
mod module;
mod pointer;
mod still;
mod tracker;

pub use calibration::{CALIBRATION_FILE, Calibration, read_calibration, write_calibration};
pub use icm42688p::{Icm42688p, IcmFact, Samples};
pub use imu::{Imu, ImuFact, Model};
pub use maths::{Rotation, Vector};
pub use module::{ModuleMouse, Moved, Reports};
pub use pointer::AirMouse;
pub use tracker::Tracker;

use crate::Step;

/// What the sensor feels at one moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Motion {
    /// In m/s2. A sensor at rest feels the Earth push it up.
    pub acceleration: Vector,
    /// In rad/s, around each axis.
    pub rotation: Vector,
}

/// The pull of the Earth, in m/s2.
const GRAVITY: f32 = 9.806_65;
const DEGREE: f32 = core::f32::consts::PI / 180.0;

/// One step of what a sensor is told before it measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Setup {
    Write(u8, u8),
    /// In microseconds.
    Wait(u32),
    /// These bits of the register have to be this. Otherwise it is another chip, or it did not start.
    Expect {
        register: u8,
        bits: u8,
        value: u8,
    },
}

impl Setup {
    /// On SPI, the highest bit of the register says that it is read.
    const fn step(self, read: u8) -> Step {
        match self {
            Self::Write(register, value) => Step::write([register, value]),
            Self::Wait(time) => Step::Wait(time),
            Self::Expect { register, .. } => Step::ask(register | read, 1),
        }
    }

    const fn accepts(self, answer: &[u8]) -> bool {
        match (self, answer) {
            (Self::Expect { bits, value, .. }, [found]) => *found & bits == value,
            (Self::Expect { .. }, _) => false,
            _ => true,
        }
    }
}

/// Three numbers of two bytes, the lowest first.
const fn numbers([x, x_high, y, y_high, z, z_high]: [u8; 6]) -> [i16; 3] {
    [i16::from_le_bytes([x, x_high]), i16::from_le_bytes([y, y_high]), i16::from_le_bytes([z, z_high])]
}

fn scaled([x, y, z]: [i16; 3], by: f32) -> Vector {
    Vector { x: f32::from(x) * by, y: f32::from(y) * by, z: f32::from(z) * by }
}
