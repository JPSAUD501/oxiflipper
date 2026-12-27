// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{SAVED_HEADER, Saved, saved_header};

use super::Vector;

const SAMPLES: usize = 200;

/// Learns what the sensor says when nothing turns: the middle one of 200 readings, on each axis.
#[derive(Clone, Debug)]
pub struct Calibration {
    axes: [[f32; SAMPLES]; 3],
    count: usize,
}

impl Calibration {
    pub const fn new() -> Self {
        Self { axes: [[0.0; SAMPLES]; 3], count: 0 }
    }

    /// How many readings it has, and how many it needs.
    pub const fn progress(&self) -> (usize, usize) {
        (self.count, SAMPLES)
    }

    /// Takes one reading of the rotation. With the last one, it gives what has to be taken away from the next ones,
    /// and starts again.
    pub fn add(&mut self, rotation: Vector) -> Option<Vector> {
        for (axis, value) in self.axes.iter_mut().zip(rotation.array()) {
            axis[self.count] = value;
        }
        self.count += 1;
        if self.count < SAMPLES {
            return None;
        }
        self.count = 0;
        Some(Vector::from(self.axes.each_mut().map(|axis| {
            axis.sort_unstable_by(f32::total_cmp);
            // There is no middle one in an even number.
            f32::midpoint(axis[SAMPLES / 2 - 1], axis[SAMPLES / 2])
        })))
    }
}

impl Default for Calibration {
    fn default() -> Self {
        Self::new()
    }
}

/// How long `calibration.data` is, which has three numbers of 8 bytes.
pub const CALIBRATION_FILE: usize = SAVED_HEADER + 24;
const KIND: u8 = 0x23;
const VERSION: u8 = 1;

/// None is a file of something else, or a damaged one, and then the sensor has to be calibrated.
pub fn read_calibration(file: &[u8]) -> Option<Vector> {
    let saved = Saved::read(KIND, file).ok().filter(|saved| saved.version == VERSION)?;
    let ([x, y, z], []) = saved.data.as_chunks() else { return None };
    let vector = Vector::from([x, y, z].map(|number| f64::from_le_bytes(*number) as f32));
    vector.array().iter().all(|number| number.is_finite()).then_some(vector)
}

pub fn write_calibration(rotation: Vector) -> [u8; CALIBRATION_FILE] {
    let mut file = [0; CALIBRATION_FILE];
    let (header, data) = file.split_at_mut(SAVED_HEADER);
    let (numbers, _) = data.as_chunks_mut();
    for (place, number) in numbers.iter_mut().zip(rotation.array()) {
        *place = f64::from(number).to_le_bytes();
    }
    header.copy_from_slice(&saved_header(KIND, VERSION, &[data]));
    file
}
