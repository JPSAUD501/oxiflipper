// SPDX-License-Identifier: GPL-3.0-only

use crate::{HEIGHT, TURN};

/// Where the noise begins.
pub const SEED: u32 = 0xf317_82ce;

/// The waves of a voice. Several at once are heard as what all of them have in common, bit by bit, which is a sound of
/// its own and not a mix.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wave(pub u8);

impl Wave {
    pub const NONE: Self = Self(0);
    pub const NOISE: Self = Self(1);
    pub const PULSE: Self = Self(2);
    pub const TRIANGLE: Self = Self(4);
    pub const SAW: Self = Self(8);
    pub const METAL: Self = Self(16);
    pub const SINE: Self = Self(32);
    /// The other two bits of a file are for no wave, and with one of them Momentum's engine knows none at all.
    const ALL: u8 = 0x3f;

    pub const fn has(self, wave: Self) -> bool {
        self.0 & wave.0 != 0
    }

    /// From 0 to 65,535. The noise only moves in a voice that has some.
    pub(crate) fn at(self, before: u32, now: u32, width: u16, noise: &mut u32) -> i32 {
        if self.0 == 0 || self.0 > Self::ALL {
            return HEIGHT / 2;
        }
        let mut all = 0xffff;
        if self.has(Self::PULSE) {
            all &= pulse(now, width);
        }
        if self.has(Self::TRIANGLE) {
            all &= triangle(now);
        }
        if self.has(Self::SAW) {
            all &= (now >> 6) & 0xffff;
        }
        if self.has(Self::SINE) {
            all &= u32::from(SINE[(now >> 15) as usize & 0x7f]) << 8;
        }
        if self.has(Self::NOISE) || self.has(Self::METAL) {
            all &= next_noise(before, now, self.has(Self::METAL), noise);
        }
        all as i32
    }
}

fn pulse(now: u32, width: u16) -> u32 {
    let width = if width == 0xfff { 0x1000 } else { u32::from(width) };
    if now >> 6 >= width << 4 { 0xffff } else { 0 }
}

/// From 0 to 65,535 and down again, twice while `now` goes to 2^22. Vibrato and the movement of the pulse go by it too.
pub const fn triangle(now: u32) -> u32 {
    let now = if now & (TURN / 2) == 0 { now } else { !now };
    (now >> 5) & 0xffff
}

fn next_noise(before: u32, now: u32, is_metal: bool, noise: &mut u32) -> u32 {
    if (before ^ now) & (TURN / 32) != 0 {
        let (tap, other) = if is_metal { (14, 8) } else { (22, 17) };
        let feedback = if *noise & 1 == 0 { 0 } else { (1 << tap) | (1 << other) };
        *noise = ((*noise >> 1) ^ feedback) & ((1 << (tap + 1)) - 1);
    }
    *noise & 0xffff
}

/// One turn. Momentum's engine has 3.1415 for pi, so it does not close by a hair.
#[rustfmt::skip]
const SINE: [u8; 128] = [
    127, 133, 139, 145, 151, 157, 163, 169, 175, 181, 186, 192, 197, 202, 207, 212,
    216, 221, 225, 229, 232, 235, 239, 241, 244, 246, 248, 250, 251, 252, 253, 253,
    254, 253, 253, 252, 251, 250, 248, 246, 244, 241, 239, 235, 232, 229, 225, 221,
    216, 212, 207, 202, 197, 192, 186, 181, 175, 169, 163, 157, 151, 145, 139, 133,
    127, 120, 114, 108, 102, 96, 90, 84, 78, 72, 67, 61, 56, 51, 46, 41,
    37, 32, 28, 25, 21, 18, 15, 12, 9, 7, 5, 3, 2, 1, 0, 0,
    0, 0, 0, 1, 2, 3, 5, 7, 9, 12, 14, 18, 21, 24, 28, 32,
    37, 41, 46, 51, 56, 61, 67, 72, 78, 84, 90, 96, 102, 108, 114, 120,
];
