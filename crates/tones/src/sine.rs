// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Pitch;

/// Samples in a second. It is far over what anybody hears, so the pulses that carry them are not heard either.
pub const RATE: u32 = 44_100;

/// A quarter of a sine in 64 steps, with both of its ends.
const QUARTER: [i16; 65] = [
    0, 804, 1608, 2410, 3212, 4011, 4808, 5602, 6393, 7179, 7962, 8739, 9512, 10278, 11039, 11793, 12539, 13279, 14010,
    14732, 15446, 16151, 16846, 17530, 18204, 18868, 19519, 20159, 20787, 21403, 22005, 22594, 23170, 23731, 24279,
    24811, 25329, 25832, 26319, 26790, 27245, 27683, 28105, 28510, 28898, 29268, 29621, 29956, 30273, 30571, 30852,
    31113, 31356, 31580, 31785, 31971, 32137, 32285, 32412, 32521, 32609, 32678, 32728, 32757, 32767,
];
/// How much of the phase is one of those steps.
const STEP: u32 = 1 << 24;

/// The sine at this place of the wave. All of a `u32` is one wave.
pub fn sine(phase: u32) -> i16 {
    let (half, within) = (phase >> 31, phase << 1);
    let is_falling = within >> 31 == 1;
    let within = (within << 1) >> 2;
    let along = if is_falling { (1 << 30) - within } else { within };
    let at = (along / STEP) as usize;
    let (before, after) = (i32::from(QUARTER[at]), i32::from(QUARTER[(at + 1).min(64)]));
    let height = before + (((after - before) * ((along % STEP) >> 9) as i32) >> 15);
    (if half == 1 { -height } else { height }) as i16
}

/// A tone of one pitch. It is right to a hundred thousandth of a hertz, however long it goes on.
#[derive(Clone, Copy, Default, Debug)]
pub struct Sine {
    phase: u32,
    step: u32,
}

impl Sine {
    pub fn new(pitch: Pitch) -> Self {
        let mut new = Self::default();
        new.tune(pitch);
        new
    }

    /// Another pitch from here on, without a click.
    pub fn tune(&mut self, pitch: Pitch) {
        self.step = ((u64::from(pitch.0) << 32) / (u64::from(RATE) * 100)) as u32;
    }

    pub fn sample(&mut self) -> i16 {
        let sample = sine(self.phase);
        self.phase = self.phase.wrapping_add(self.step);
        sample
    }
}

/// How much of a sample is left at this volume, in parts of 32,768. It goes with the third power, as the volume of a
/// note does in the speaker, so that the steps are even to the ear.
pub const fn loudness(volume: u8) -> i32 {
    let volume = if volume > 100 { 100 } else { volume as i32 };
    volume * volume * volume / 100 * 32_768 / 10_000
}
