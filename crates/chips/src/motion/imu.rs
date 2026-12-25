// SPDX-License-Identifier: GPL-3.0-only

use super::{DEGREE, GRAVITY, Motion, Setup, Vector, numbers, scaled};
use crate::bus::whole;
use crate::{Chip, Failed, Step};

const LOOK_AGAIN: u32 = 200_000;
/// A little more often than 100 times a second.
const REST: u32 = 9_000;
const NOT_YET: u32 = 1_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model {
    Bmi160,
    Lsm6ds3trc,
    Lsm6dso,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ImuFact {
    Motion(Motion),
    /// None of the sensors is there.
    Missing,
}

/// Finds one of the sensors, and reads it 100 times a second.
pub struct Imu {
    looking_at: usize,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// The steps of [`Model::setup`], one after the other.
    Setup(usize),
    /// Asks an LSM6DS whether both halves are new. The BMI160 always has a reading that is at most 2.5 ms old.
    Ready,
    Read,
    Rest(u32),
    Again,
}

/// Where to look, in this order. Each of them has a pin that chooses between two addresses. On the modules it chooses
/// the first one that each has here.
const PLACES: [(Model, u8); 6] = [
    (Model::Bmi160, 0x69),
    (Model::Lsm6ds3trc, 0x6A),
    (Model::Lsm6dso, 0x6B),
    (Model::Bmi160, 0x68),
    (Model::Lsm6ds3trc, 0x6B),
    (Model::Lsm6dso, 0x6A),
];

impl Model {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bmi160 => "BMI160",
            Self::Lsm6ds3trc => "LSM6DS3TR-C",
            Self::Lsm6dso => "LSM6DSO",
        }
    }

    /// All of them measure up to 4 g and up to 2000 degrees per second.
    const fn setup(self) -> &'static [Setup] {
        match self {
            Self::Bmi160 => &[
                Setup::Expect { register: 0x00, bits: 0xFF, value: 0xD1 },
                Setup::Write(0x7E, 0xB6),
                Setup::Wait(10_000),
                // 400 times a second. While it sleeps, it needs a moment after each write.
                Setup::Write(0x40, 0x2A),
                Setup::Wait(1_000),
                Setup::Write(0x41, 0x05),
                Setup::Wait(1_000),
                Setup::Write(0x42, 0x2A),
                Setup::Wait(1_000),
                Setup::Write(0x43, 0x00),
                Setup::Wait(1_000),
                // Wakes the acceleration, and then the rotation.
                Setup::Write(0x7E, 0x11),
                Setup::Wait(5_000),
                Setup::Write(0x7E, 0x15),
                Setup::Wait(80_000),
                // It accepted all of that.
                Setup::Expect { register: 0x02, bits: 0x1E, value: 0 },
            ],
            Self::Lsm6ds3trc => &[
                Setup::Expect { register: 0x0F, bits: 0xFF, value: 0x6A },
                Setup::Write(0x12, 0x01),
                Setup::Wait(1_000),
                // Both bytes of a number are from the same moment, and a read goes on to the next register.
                Setup::Write(0x12, 0x44),
                // 104 times a second.
                Setup::Write(0x10, 0x4A),
                Setup::Write(0x11, 0x4C),
            ],
            Self::Lsm6dso => &[
                Setup::Expect { register: 0x0F, bits: 0xFF, value: 0x6C },
                Setup::Write(0x12, 0x01),
                Setup::Wait(1_000),
                Setup::Write(0x12, 0x44),
                Setup::Write(0x10, 0x48),
                Setup::Write(0x11, 0x4C),
            ],
        }
    }

    /// The rotation and then the acceleration, in each of them.
    const fn first(self) -> u8 {
        match self {
            Self::Bmi160 => 0x0C,
            Self::Lsm6ds3trc | Self::Lsm6dso => 0x22,
        }
    }

    fn motion(self, rotation: [i16; 3], acceleration: [i16; 3]) -> Motion {
        // What one step is: of 4 g and 2000 degrees in 32768, and what ST gives for its own.
        let (gravity, degrees) = match self {
            Self::Bmi160 => (4.0 / 32768.0, 2000.0 / 32768.0),
            Self::Lsm6ds3trc | Self::Lsm6dso => (0.122e-3, 0.070),
        };
        // The boards have the sensors turned in other ways, and a person holds all of them the same.
        let held = |Vector { x, y, z }: Vector| match self {
            Self::Bmi160 => Vector { x, y, z },
            Self::Lsm6ds3trc => Vector { x: y, y: x, z: -z },
            Self::Lsm6dso => Vector { x: y, y: z, z: x },
        };
        Motion {
            acceleration: held(scaled(acceleration, gravity * GRAVITY)),
            rotation: held(scaled(rotation, degrees * DEGREE)),
        }
    }
}

impl Imu {
    pub const fn new() -> Self {
        Self { looking_at: 0, at: At::Setup(0) }
    }

    /// The one it is reading. None while it looks for it.
    pub const fn model(&self) -> Option<Model> {
        match self.at {
            At::Setup(_) | At::Again => None,
            _ => Some(self.place().0),
        }
    }

    const fn place(&self) -> (Model, u8) {
        PLACES[self.looking_at]
    }

    fn next_place(&mut self) -> Option<ImuFact> {
        self.looking_at = (self.looking_at + 1) % PLACES.len();
        if self.looking_at == 0 {
            self.at = At::Again;
            return Some(ImuFact::Missing);
        }
        self.at = At::Setup(0);
        None
    }
}

impl Default for Imu {
    fn default() -> Self {
        Self::new()
    }
}

impl Chip for Imu {
    type Fact = ImuFact;

    fn address(&self) -> Option<u8> {
        Some(self.place().1)
    }

    fn step(&self) -> Step {
        let model = self.place().0;
        match self.at {
            At::Setup(which) => model.setup()[which].step(0),
            At::Ready => Step::ask(0x1E, 1),
            At::Read => Step::ask(model.first(), 12),
            At::Rest(time) => Step::Wait(time),
            At::Again => Step::Wait(LOOK_AGAIN),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<ImuFact> {
        let model = self.place().0;
        let Ok(bytes) = answer else {
            if let At::Setup(_) = self.at {
                return self.next_place();
            }
            // It was there until now, so it is looked for from the start.
            (self.looking_at, self.at) = (0, At::Again);
            return Some(ImuFact::Missing);
        };
        let first = if model == Model::Bmi160 { At::Read } else { At::Ready };
        self.at = match self.at {
            At::Setup(which) if !model.setup()[which].accepts(bytes) => return self.next_place(),
            At::Setup(which) if which + 1 < model.setup().len() => At::Setup(which + 1),
            At::Setup(_) | At::Rest(_) => first,
            At::Again => At::Setup(0),
            At::Ready if bytes.first().is_some_and(|status| status & 3 == 3) => At::Read,
            At::Ready => At::Rest(NOT_YET),
            At::Read => {
                self.at = At::Rest(REST);
                let bytes: [u8; 12] = whole(answer)?;
                let (rotation, acceleration) = bytes.split_at(6);
                let (rotation, acceleration) = (whole(Ok(rotation))?, whole(Ok(acceleration))?);
                return Some(ImuFact::Motion(model.motion(numbers(rotation), numbers(acceleration))));
            }
        };
        None
    }

    fn off(&self) -> Option<Step> {
        self.model().map(|model| match model {
            // After a reset it sleeps.
            Model::Bmi160 => Step::write([0x7E, 0xB6]),
            Model::Lsm6ds3trc | Model::Lsm6dso => Step::write([0x10, 0, 0]),
        })
    }
}
