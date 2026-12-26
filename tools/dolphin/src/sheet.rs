// SPDX-License-Identifier: GPL-3.0-only

//! All the pictures of an animation side by side, in the order that they play, to look at them.

use std::{io, path::Path};

use crate::picture::{Ink, Picture};

/// About as wide as a sheet gets, in dots of the display.
const ACROSS: i32 = 512;
const SCALE: i32 = 3;
const AIR: i32 = 4;

/// A picture that stays is there once.
pub fn save(path: &Path, passive: &[Picture], active: &[Picture]) -> io::Result<()> {
    let mut seen: Vec<&Picture> = Vec::new();
    for part in [passive, active] {
        let changes = part.iter().zip(0..).filter(|(picture, at)| *at == 0 || part[at - 1] != **picture);
        seen.extend(changes.map(|(picture, _)| picture));
    }
    sheet(&seen).save(path)
}

fn sheet(pictures: &[&Picture]) -> Picture {
    let (width, height) = (pictures[0].width, pictures[0].height);
    let columns = (ACROSS / width) as usize;
    let (across, down) = (width * SCALE + AIR, height * SCALE + AIR);
    let mut sheet = Picture::new(across * columns as i32, down * pictures.len().div_ceil(columns) as i32);
    for (row, line) in (0..).zip(pictures.chunks(columns)) {
        for (column, picture) in (0..).zip(line) {
            let (left, top) = (column * across, row * down);
            for (x, y) in picture.places().filter(|(x, y)| picture.is_dark(*x, *y)) {
                sheet.fill(left + x * SCALE, top + y * SCALE, SCALE, SCALE, Ink::Dark);
            }
            sheet.fill(left + width * SCALE, top, 1, height * SCALE, Ink::Dark);
        }
        sheet.fill(0, (row + 1) * down - AIR / 2, sheet.width, 1, Ink::Dark);
    }
    sheet
}
