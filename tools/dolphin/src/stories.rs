// SPDX-License-Identifier: GPL-3.0-only

//! The animations of the theme. Each is a small story that nobody has to read: what is said in words would need two
//! languages, and an animation has one.
//!
//! A story is drawn from the time alone, so how many pictures it has in a second is only a number. All of them begin and
//! end with the dolphin at home, as [`stage`](crate::stage) says. The upper right corner stays empty for the clock.

pub mod deep;
pub mod moods;
pub mod night;
pub mod surface;

use std::panic::resume_unwind;

use crate::{
    dolphin::Dolphin,
    motion::{eased, thrown},
    picture::{Ink, Picture, Point},
    stage::{HOME, SEA},
    theme::{ACROSS, Animation, Film, film},
};

pub struct Story {
    pub name: &'static str,
    anger: [u8; 2],
    level: [u8; 2],
    weight: u8,
    per_second: u8,
    passive: Part,
    active: Part,
}

struct Part {
    seconds: u8,
    /// All that there is at this time, in seconds.
    draw: fn(&mut Picture, f32),
}

impl Story {
    pub fn draw(&self) -> Animation {
        let film = |part: &Part| film(&ACROSS, part.seconds, self.per_second, part.draw);
        Animation {
            name: self.name,
            anger: self.anger,
            level: self.level,
            weight: self.weight,
            film: Film { per_second: self.per_second, passive: film(&self.passive), active: film(&self.active) },
        }
    }
}

pub fn all() -> impl Iterator<Item = &'static Story> {
    [&surface::ALL[..], &deep::ALL, &night::ALL, &moods::ALL].into_iter().flatten()
}

/// Each picture is thought about dot by dot, so all of them are drawn at the same time.
pub fn draw(stories: &[&'static Story]) -> Vec<Animation> {
    std::thread::scope(|scope| {
        let drawn: Vec<_> = stories.iter().map(|story| scope.spawn(|| story.draw())).collect();
        drawn.into_iter().map(|story| story.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

/// Of the moods from 0 to 14, those in which it is well.
const HAPPY: [u8; 2] = [0, 9];
const DARK: Ink = Ink::Dark;

/// As it is at home, but there, and heading so.
const fn at(x: f32, y: f32, heading: f32) -> Dolphin {
    Dolphin { at: (x, y), heading, ..HOME }
}

/// Deep down, where one sees all of it.
const fn below(x: f32, y: f32, heading: f32) -> Dolphin {
    Dolphin { heading, ..Dolphin::new(x, y, HOME.size) }
}

/// The tip of its beak, as it is drawn.
fn beak(dolphin: Dolphin) -> Point {
    dolphin.settles().place(0.0, 0.0)
}

/// Where its call comes from: the front of its head.
fn forehead(dolphin: Dolphin) -> Point {
    let (x, y) = dolphin.settles().place(0.10, 0.10);
    (x - 2.0, y)
}

/// So many lines, one after the other.
pub fn call(time: f32, from: f32, lines: usize) -> Vec<f32> {
    (0..lines).map(|line| (time - from - 0.22 * line as f32) / 0.9).collect()
}

/// Its fin, as it greets with that.
pub fn greeting(time: f32) -> f32 {
    66.0 + 28.0 * (time * 12.0).sin()
}

/// 1 in a moment, and less just before and after it.
pub fn bump(time: f32, moment: f32, wide: f32) -> f32 {
    1.0 - eased(0.0, wide, (time - moment).abs())
}

/// What runs off somebody who got wet.
fn drops(on: &mut Picture, (x, y): Point, age: f32, ink: Ink) {
    for drop in 0..6 {
        let age = (age - 0.05 * drop as f32) / 0.75;
        if (0.0..1.0).contains(&age) {
            let side = drop as f32 - 2.5;
            let place = thrown((x + side * 2.0, y), (x + side * 8.0, SEA as f32), 4.0, age);
            on.fill(place.0 as i32, place.1 as i32, 1 + drop % 2, 2, ink);
        }
    }
}
