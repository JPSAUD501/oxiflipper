// SPDX-License-Identifier: GPL-3.0-only

//! The same stories for the display held upright, 64 dots wide and 128 tall. None of them is a wide picture made smaller:
//! each is told again for the height, with the sky over the water and the deep under it. The body, the things and the way
//! they move are those of the wide ones.
//!
//! The first 10 rows of the display have the clock and the battery over the picture, so nothing that matters is there.

mod deep;
mod moods;
mod night;
mod stage;
mod surface;

use std::panic::resume_unwind;

use crate::{
    picture::Picture,
    theme::{Film, film},
};

pub use stage::HELD;

/// The upright pictures of the animation with this name.
struct Story {
    name: &'static str,
    per_second: u8,
    passive: Part,
    active: Part,
}

/// So many seconds, and all that there is at each of their moments.
type Part = (u8, fn(&mut Picture, f32));

/// Those whose name is one of these, all at the same time.
pub fn draw(is_wanted: impl Fn(&str) -> bool) -> Vec<(&'static str, Film)> {
    let all = [&surface::ALL[..], &deep::ALL, &night::ALL, &moods::ALL].into_iter().flatten();
    std::thread::scope(|scope| {
        let drawn: Vec<_> =
            all.filter(|story| is_wanted(story.name)).map(|story| scope.spawn(|| (story.name, story.film()))).collect();
        drawn.into_iter().map(|story| story.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

impl Story {
    fn film(&self) -> Film {
        let film = |(seconds, draw): Part| film(&HELD, seconds, self.per_second, draw);
        Film { per_second: self.per_second, passive: film(self.passive), active: film(self.active) }
    }
}
