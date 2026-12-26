// SPDX-License-Identifier: GPL-3.0-only

//! The save of a camera for the pictures in docs/screens: two landscapes of ours, of which the second was deleted.
//!
//! The files of a scene are text, so each line of a tile is one: two letters of a byte, or one of two bytes.

use crate::photo::{HEIGHT, WIDTH};

const SIZE: usize = 0x4000;
const PLACES: usize = 0x11B2;

pub const SAVE: &str = match core::str::from_utf8(&BYTES) {
    Ok(text) => text,
    Err(_) => panic!("it is not text"),
};

const BYTES: [u8; SIZE] = {
    let mut bytes = [0; SIZE];
    // This is no place in the album.
    bytes[PLACES + 1] = 0x7F;
    let mut at = 0;
    while at < 2 {
        draw(at, &mut bytes);
        at += 1;
    }
    bytes
};

/// As the camera mixes its four shades.
const MIX: [[usize; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// How dark it is, from 0 to 48.
const fn level(x: usize, y: usize, at: usize) -> usize {
    let (sun_x, sun_y) = (92 - 60 * at, 30);
    let (from_x, from_y) = (x.abs_diff(sun_x), y.abs_diff(sun_y));
    let mountain = 38 + (x + 14 + 20 * at).abs_diff(44) * 3 / 4;
    let other = 52 + (x + 30 * at).abs_diff(98) * 2 / 3;
    let shore = 84;
    if y >= shore {
        // The sun is in the water too.
        return if from_x < 12 && y % 6 < 3 { 6 } else { 20 + (y - shore) / 3 + y % 4 };
    }
    if y > mountain {
        return if y < 52 && y < mountain + 9 { 3 } else { 36 - (y - 38) / 3 };
    }
    if y > other {
        return 23;
    }
    if from_x * from_x + from_y * from_y < 170 {
        return 0;
    }
    20 - y / 5
}

const fn draw(at: usize, bytes: &mut [u8; SIZE]) {
    let mut y = 0;
    while y < HEIGHT {
        let mut tile = 0;
        while tile < WIDTH / 8 {
            let (mut low, mut high, mut bit) = (0_u8, 0_u8, 0);
            while bit < 8 {
                let x = tile * 8 + bit;
                let shade = (level(x, y, at) + MIX[y % 4][x % 4]) / 16;
                let shade = if shade > 3 { 3 } else { shade as u8 };
                low = low << 1 | shade & 1;
                high = high << 1 | shade >> 1;
                bit += 1;
            }
            if high < 0x80 {
                low &= 0x7F;
            } else {
                // The first byte of a letter of two, which starts with 110, and is not one of the two that nobody uses.
                low = low & 0x1F | 0xC2;
                high = high & 0x3F | 0x80;
            }
            let place = 0x2000 + at * 0x1000 + (y / 8 * (WIDTH / 8) + tile) * 16 + y % 8 * 2;
            bytes[place] = low;
            bytes[place + 1] = high;
            tile += 1;
        }
        y += 1;
    }
}
