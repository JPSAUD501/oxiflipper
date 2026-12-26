// SPDX-License-Identifier: GPL-3.0-only

//! The same dolphin for the display held upright, 64 dots wide and 128 tall. Nothing here is a wide picture made smaller:
//! each is laid out for the height, with the sky over the water and the deep under it. The body, the props and the way they
//! are drawn are shared with the wide ones.
//!
//! The first 10 rows of the display have the clock and the battery over the picture, so nothing that matters is there.

pub mod parts;
mod stories;

use std::{f32::consts::TAU, io, path::Path};

use crate::{
    dolphin::Dolphin,
    picture::{Ink, Picture},
    props::{Thing, wave},
    theme,
};

pub use stories::all;

pub const WIDTH: i32 = 64;
pub const HEIGHT: i32 = 128;

/// The pictures that a wide animation of the same name has for the display held upright.
pub struct Film {
    pub name: &'static str,
    pub per_second: u8,
    pub passive: Vec<Picture>,
    pub active: Vec<Picture>,
}

/// Each goes into a folder of its own in that of its animation: see docs/architecture/packs.md.
pub fn save(films: &[Film], theme: &Path) -> io::Result<()> {
    films.iter().try_for_each(|film| {
        let folder = theme.join("Anims").join(film.name).join("upright");
        theme::save_film(&folder, film.per_second, &film.passive, &film.active)
    })
}

/// So many pictures, each drawn from its number.
fn film(steps: i32, draw: impl Fn(i32, &mut Picture)) -> Vec<Picture> {
    let picture = |step| {
        let mut picture = Picture::new(WIDTH, HEIGHT);
        draw(step, &mut picture);
        picture
    };
    (0..steps).map(picture).collect()
}

/// A value on its way from one key picture to the next. It leaves slowly and arrives slowly, and rests before the first and
/// after the last.
fn key(keys: &[(i32, f32)], step: i32) -> f32 {
    let Some(next) = keys.iter().position(|(at, _)| *at > step) else { return keys[keys.len() - 1].1 };
    let Some(before) = next.checked_sub(1) else { return keys[0].1 };
    let ((from, one), (to, other)) = (keys[before], keys[next]);
    let part = (step - from) as f32 / (to - from) as f32;
    one + (other - one) * part * part * (3.0 - 2.0 * part)
}

/// It stands in the water as in the firmware: the tail down, the head turned to the right.
pub fn stands(x: f32, y: f32, size: f32) -> Dolphin {
    Dolphin { heading: 82.0, bend: 16.0, nod: -52.0, tail: -12.0, ..Dolphin::new(x, y, size) }
}

/// The same with its beak up.
fn looks_up(x: f32, y: f32, size: f32) -> Dolphin {
    Dolphin { heading: 88.0, bend: 6.0, nod: 0.0, ..stands(x, y, size) }
}

/// It keeps its place with the tail, once to and fro in so many steps, and the rest of it hardly moves.
fn treads(dolphin: Dolphin, step: i32, round: i32) -> Dolphin {
    let part = step.rem_euclid(round) as f32 / round as f32 * TAU;
    let (x, y) = dolphin.at;
    Dolphin { tail: dolphin.tail + 16.0 * part.sin(), at: (x, y - (1.0 - part.cos()).round()), ..dolphin }
}

/// How the water looks under its surface: short lines, fewer and fewer of them.
fn deep(on: &mut Picture, y: i32, step: i32, ink: Ink) {
    for (under, most, apart) in [(5, 5, 14), (9, 3, 22), (17, 4, 37), (28, 2, 29), (41, 3, 53)] {
        for x in (0..WIDTH).filter(|x| (x + step / 2 + 3 * under).rem_euclid(apart) < most) {
            on.dot(x, y + under, ink);
        }
    }
}

/// The surface goes over everything, dark on what is light and light on what is dark, so that one sees who is in the water.
fn surface(on: &mut Picture, y: i32, step: i32) {
    for x in 0..WIDTH {
        let y = y + wave(x, step);
        on.dot(x, y, if on.is_dark(x, y) { Ink::Light } else { Ink::Dark });
    }
}

/// It looks the other way than it was drawn.
fn put_mirrored(on: &mut Picture, thing: Thing, x: i32, y: i32) {
    let width = thing.iter().map(|line| line.len() as i32).max().unwrap_or(0);
    for (row, line) in (y..).zip(thing) {
        for (column, letter) in (0..).zip(line.bytes()) {
            match letter {
                b'#' => on.dot(x + width - 1 - column, row, Ink::Dark),
                b'o' => on.dot(x + width - 1 - column, row, Ink::Light),
                _ => {}
            }
        }
    }
}

/// Drops that something throws up as it goes through the surface. Each flies on its own, and falls back.
fn spray(on: &mut Picture, x: i32, sea: i32, step: i32, ink: Ink) {
    for (aside, fast) in [(-1.3, 2.6), (-0.8, 3.6), (-0.4, 4.6), (0.1, 5.2), (0.5, 4.3), (0.9, 3.4), (1.4, 2.4)] {
        let time = step as f32;
        let up = fast * time - 0.34 * time * time;
        if step > 0 && up > 0.0 {
            let (x, y) = (x as f32 + aside * time, sea as f32 - up);
            on.fill(x.round() as i32, y.round() as i32, 1, 1 + (fast / 3.0) as i32, ink);
        }
    }
}
