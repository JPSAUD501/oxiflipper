// SPDX-License-Identifier: GPL-3.0-only

//! A photo of the display, as the BMP file that both camera apps leave on the card.
//!
//! The file is the [`HEADER`] and then the 64 [`row`]s from the bottom. Camera Suite keeps it as `/ext/DCIM`, and the app
//! for Mayhem in the `DCIM` of its own folder, each named after the [moment](name) it was taken.

use crate::{BYTES, WIDTH};

pub const HEIGHT: usize = 64;

/// How long the file is.
pub const LENGTH: usize = HEADER.len() + HEIGHT * BYTES;

/// 128 by 64 dots of one bit, where 0 is black and 1 is white.
pub const HEADER: [u8; 62] = [
    0x42, 0x4D, 0x3E, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x00, 0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x80,
    0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0xFF, 0xFF, 0xFF, 0x00,
];

/// A row of the file, where 0 is the first after the header. `is_dark` says what the display shows at a place, so the file
/// looks as the person saw it.
pub fn row(at: usize, is_dark: impl Fn(usize, usize) -> bool) -> [u8; BYTES] {
    let y = (HEIGHT - 1).saturating_sub(at);
    let mut bytes = [0; BYTES];
    for x in (0..WIDTH).filter(|x| !is_dark(*x, y)) {
        bytes[x / 8] |= 0x80 >> (x % 8);
    }
    bytes
}

/// When a photo was taken, by the clock of the Flipper.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The name of the file, such as `20261225-183000.bmp`.
pub fn name(moment: &Moment) -> [u8; 19] {
    let mut name = *b"00000000-000000.bmp";
    let parts = [
        (0, 4, moment.year),
        (4, 2, moment.month.into()),
        (6, 2, moment.day.into()),
        (9, 2, moment.hour.into()),
        (11, 2, moment.minute.into()),
        (13, 2, moment.second.into()),
    ];
    for (at, digits, mut number) in parts {
        for place in name[at..at + digits].iter_mut().rev() {
            // The rest of a division by ten fits in a byte.
            *place += (number % 10) as u8;
            number /= 10;
        }
    }
    name
}
