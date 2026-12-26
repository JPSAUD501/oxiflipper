// SPDX-License-Identifier: GPL-3.0-only

//! An animation to look at: all its pictures side by side in the order that they play, or as a film at its true speed.

use std::{fs::File, io, io::BufWriter, path::Path};

use crate::{
    picture::{Ink, Picture},
    theme::{Animation, HEIGHT, WIDTH},
};

const COLUMNS: usize = 6;
const ROWS: usize = 10;
const SCALE: i32 = 2;
const AIR: i32 = 10;

/// A picture, the step at which it comes, and how many steps it stays.
#[derive(Clone, Copy)]
struct Shown<'a> {
    picture: &'a Picture,
    step: usize,
    stays: usize,
}

fn shown(steps: &[Picture]) -> Vec<Shown<'_>> {
    let mut all: Vec<Shown<'_>> = Vec::new();
    for (step, picture) in steps.iter().enumerate() {
        match all.last_mut() {
            Some(last) if last.picture == picture => last.stays += 1,
            _ => all.push(Shown { picture, step, stays: 1 }),
        }
    }
    all
}

/// As it is with the device on its side, and as it is upright. A picture that stays is there once, with its step under it
/// and a dot for each step that it stays.
pub fn save(animation: &Animation, folder: &Path) -> io::Result<()> {
    for (part, steps) in [("", &animation.passive), (".key", &animation.active)] {
        for (page, shown) in shown(steps).chunks(COLUMNS * ROWS).enumerate() {
            let name = |kind: &str| folder.join(format!("{}{part}.{page}{kind}.png", animation.name));
            sheet(shown, COLUMNS, SCALE).save(&name(""))?;
            let upright: Vec<Picture> = shown.iter().map(|one| half(one.picture)).collect();
            let upright: Vec<_> = shown.iter().zip(&upright).map(|(one, picture)| Shown { picture, ..*one }).collect();
            sheet(&upright, 2 * COLUMNS, SCALE).save(&name(".upright"))?;
        }
    }
    Ok(())
}

/// A few of the pictures in their own size, which is what the repository has of an animation: eight from all along the part
/// that goes round, and four of what a key does.
pub fn small(animation: &Animation) -> io::Result<Vec<u8>> {
    let mut few = Vec::new();
    for (steps, count) in [(&animation.passive, 8), (&animation.active, 4)] {
        let shown = shown(steps);
        // The first and the last are at rest in every animation.
        let last = shown.len().saturating_sub(1);
        few.extend((1..=count).filter_map(|at| shown.get(at * last / (count + 1)).copied()));
    }
    let mut file = Vec::new();
    sheet(&few, 4, 1).write(&mut file)?;
    Ok(file)
}

fn sheet(shown: &[Shown<'_>], columns: usize, scale: i32) -> Picture {
    let (width, height) = shown.first().map_or((WIDTH, HEIGHT), |one| (one.picture.width, one.picture.height));
    let (across, down) = (width * scale + 4, height * scale + AIR);
    let mut sheet = Picture::new(across * columns as i32, down * shown.len().div_ceil(columns) as i32);
    for (row, line) in (0..).zip(shown.chunks(columns)) {
        for (column, one) in (0..).zip(line) {
            let (left, top) = (column * across, row * down);
            enlarge(&mut sheet, one.picture, (left, top), scale);
            let under = top + height * scale;
            sheet.fill(left, under, width * scale, 1, Ink::Dark);
            sheet.fill(left + width * scale, top, 1, height * scale + 1, Ink::Dark);
            for (digit, letter) in (0..).zip(one.step.to_string().bytes()) {
                number(&mut sheet, letter - b'0', left + 2 + 4 * digit, under + 3);
            }
            for stays in 0..one.stays.min(50) as i32 {
                sheet.fill(left + 18 + 3 * stays, under + 4, 2, 2, Ink::Dark);
            }
        }
    }
    sheet
}

fn enlarge(on: &mut Picture, picture: &Picture, (left, top): (i32, i32), scale: i32) {
    for (x, y) in picture.places().filter(|(x, y)| picture.is_dark(*x, *y)) {
        on.fill(left + x * scale, top + y * scale, scale, scale, Ink::Dark);
    }
}

/// Three dots wide, each row in three bits.
fn number(on: &mut Picture, digit: u8, x: i32, y: i32) {
    const DIGITS: [[u8; 5]; 10] = [
        [7, 5, 5, 5, 7],
        [2, 6, 2, 2, 7],
        [7, 1, 7, 4, 7],
        [7, 1, 3, 1, 7],
        [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7],
        [7, 4, 7, 5, 7],
        [7, 1, 2, 2, 2],
        [7, 5, 7, 5, 7],
        [7, 5, 7, 1, 7],
    ];
    for (row, bits) in (0..).zip(DIGITS[usize::from(digit % 10)]) {
        for column in (0..3).filter(|column| bits >> (2 - column) & 1 == 1) {
            on.dot(x + column, y + row, Ink::Dark);
        }
    }
}

/// Goes round, and plays what a key does once in each round, as it is on the device.
pub fn save_film(animation: &Animation, folder: &Path) -> io::Result<()> {
    const LARGE: i32 = 4;
    let steps: Vec<Picture> = animation.passive.iter().chain(&animation.active).cloned().collect();
    let shown = shown(&steps);
    let file = File::create(folder.join(format!("{}.film.png", animation.name)))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), (WIDTH * LARGE) as u32, (HEIGHT * LARGE) as u32);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::One);
    encoder.set_animated(shown.len() as u32, 0)?;
    let mut writer = encoder.write_header()?;
    for one in &shown {
        let mut picture = Picture::new(WIDTH * LARGE, HEIGHT * LARGE);
        enlarge(&mut picture, one.picture, (0, 0), LARGE);
        writer.set_frame_delay(one.stays as u16, u16::from(animation.per_second))?;
        writer.write_image_data(&picture.bits())?;
    }
    Ok(writer.finish()?)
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
