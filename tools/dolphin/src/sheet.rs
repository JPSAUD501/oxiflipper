// SPDX-License-Identifier: GPL-3.0-only

//! All the pictures of an animation side by side, in the order that they play, to look at them.

use std::{io, path::Path};

use crate::{
    picture::{Ink, Picture},
    theme::{Animation, HEIGHT, WIDTH},
};

const COLUMNS: usize = 4;
const SCALE: i32 = 3;
const AIR: i32 = 4;

/// As it is with the device on its side, and as it is upright. A picture that stays is there once.
pub fn save(animation: &Animation, folder: &Path) -> io::Result<()> {
    let mut seen: Vec<&Picture> = Vec::new();
    for part in [&animation.passive, &animation.active] {
        let changes = part.iter().zip(0..).filter(|(picture, at)| *at == 0 || part[at - 1] != **picture);
        seen.extend(changes.map(|(picture, _)| picture));
    }
    let upright: Vec<Picture> = seen.iter().map(|picture| half(picture)).collect();
    sheet(&seen, COLUMNS).save(&folder.join(format!("{}.png", animation.name)))?;
    sheet(&upright.iter().collect::<Vec<_>>(), 2 * COLUMNS)
        .save(&folder.join(format!("{}.upright.png", animation.name)))
}

fn sheet(pictures: &[&Picture], columns: usize) -> Picture {
    let (width, height) = pictures.first().map_or((WIDTH, HEIGHT), |first| (first.width, first.height));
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

/// As the device shows it upright: see `half` in crates/animations.
fn half(picture: &Picture) -> Picture {
    let mut half = Picture::new(picture.width / 2, picture.height / 2);
    let dark = picture.places().filter(|(x, y)| picture.is_dark(*x, *y)).count() as i32;
    let least = if 2 * dark > picture.width * picture.height { 3 } else { 2 };
    for (x, y) in half.places() {
        let dots = [(0, 0), (1, 0), (0, 1), (1, 1)];
        if dots.iter().filter(|(dx, dy)| picture.is_dark(2 * x + dx, 2 * y + dy)).count() >= least {
            half.dot(x, y, Ink::Dark);
        }
    }
    half
}
