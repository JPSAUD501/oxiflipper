// SPDX-License-Identifier: GPL-3.0-only

//! Where the upright stories play. The sky, the sea and its ground are all in one picture, so nothing has to come into view:
//! the dolphin goes there, and what lies on the ground comes up out of the sand. Each story begins and ends with the same
//! picture, which is also how the one in the firmware rests on an upright display: see `stands` in crates/animations.

use std::{cell::Cell, f32::consts::TAU, ops::Range};

use crate::{
    dolphin::{Dolphin, Eye},
    motion::eased,
    picture::{Ink, Picture, Point, distance},
    stage::{BED, Light, Water, bubble, ground},
    theme::Held,
};

pub const HOME: Dolphin =
    Dolphin { heading: 82.0, bend: 16.0, nod: -52.0, tail: -12.0, ..Dolphin::new(27.0, 66.0, 60.0) };
/// The same with its beak up.
pub const UP: Dolphin = Dolphin { heading: 88.0, bend: 6.0, nod: 0.0, tail: -6.0, ..HOME };
pub const LIT: Dolphin = Dolphin { is_moonlit: true, ..HOME };
/// The row of the surface, and that of the ground.
pub const SEA: i32 = 58;
pub const GROUND: i32 = 119;

pub const HELD: Held = Held { width: 64, height: 128, home, sea: SEA, acts: 128 };

fn home() -> Picture {
    let (mut home, stage) = (Picture::new(HELD.width, HELD.height), Stage::new(0.0, 1.0));
    stage.sea(&mut home, Light::Day);
    stage.show(&mut home, HOME);
    stage.surface(&mut home);
    home
}

impl Dolphin {
    pub const fn with(self, eye: Eye) -> Self {
        Self { eye, ..self }
    }

    pub const fn by(self, x: f32, y: f32) -> Self {
        Self { at: (self.at.0 + x, self.at.1 + y), ..self }
    }
}

/// Under the water it is a little smaller, or it would not fit from side to side.
pub const fn lies(x: f32, y: f32, heading: f32) -> Dolphin {
    Dolphin { at: (x, y), heading, bend: 14.0, nod: 0.0, tail: 0.0, size: 46.0, ..HOME }
}

/// The tip of its beak, as it is drawn.
pub fn beak(dolphin: Dolphin) -> Point {
    dolphin.settles_by(&HOME).place(0.0, 0.0)
}

/// Where its call comes from.
pub fn forehead(dolphin: Dolphin) -> Point {
    dolphin.settles_by(&HOME).place(0.08, 0.10)
}

/// The top of its head, where it breathes and where somebody may stand.
pub fn head(dolphin: Dolphin) -> Point {
    dolphin.settles_by(&HOME).place(0.17, 0.16)
}

/// The sea of a story, at one of its moments.
pub struct Stage {
    /// As it is with nobody in it.
    pub water: Water,
    /// The same with all that is in it by now.
    parted: Cell<Option<Water>>,
    /// How much of the story is over, from 0 to 1.
    part: f32,
}

impl Stage {
    pub fn new(time: f32, seconds: f32) -> Self {
        Self { water: Water::new(time, seconds).on_row(SEA), parted: Cell::new(None), part: time / seconds }
    }

    fn with<T>(&self, change: impl FnOnce(&mut Water) -> T) -> T {
        let mut water = self.parted.get().unwrap_or(self.water);
        let given = change(&mut water);
        self.parted.set(Some(water));
        given
    }

    /// Draws one that is in the water, or over it, or under it.
    pub fn show(&self, on: &mut Picture, dolphin: Dolphin) {
        if (-60.0..190.0).contains(&dolphin.at.1) {
            let dolphin = dolphin.settles_by(&HOME);
            self.with(|water| water.parts(dolphin.wades(water.float(dolphin.at.0))));
            dolphin.draw(on);
        }
    }

    /// The row on which something floats that goes so far to each side of its middle.
    pub fn holds(&self, x: f32, half: f32) -> f32 {
        self.with(|water| water.holds(x, half))
    }

    /// Something goes through the surface here, or did so many seconds ago.
    pub fn splash(&self, on: &mut Picture, x: f32, age: f32, force: f32, ink: Ink) {
        self.with(|water| water.splash(on, x, age, force, ink));
    }

    /// The drops of a flight that began at 0.
    pub fn sprays(&self, on: &mut Picture, time: f32, light: Light) {
        self.splash(on, 24.0, time - 0.12, 1.2, light.ink());
        self.splash(on, 44.0, time - 1.12, 1.4, light.ink());
    }

    /// Something that goes round a whole number of times in the story, and takes about so many seconds for it.
    fn turn(&self, takes: f32) -> f32 {
        self.water.turns((takes * 1000.0) as u32) * TAU
    }

    /// It keeps its place with the tail.
    pub fn treads(&self, dolphin: Dolphin) -> Dolphin {
        Dolphin { tail: dolphin.tail + 7.0 * self.turn(2.6).sin(), ..dolphin }
    }

    /// How the water looks under its surface: short lines, fewer and fewer of them.
    pub fn deep(&self, on: &mut Picture, light: Light) {
        for (under, most, apart, turns) in
            [(5, 5, 14, 2), (9, 3, 22, 1), (17, 4, 37, 1), (28, 2, 29, 1), (41, 3, 53, 1)]
        {
            let shift = (self.part * (apart * turns) as f32) as i32;
            for x in (0..on.width).filter(|x| (x + shift + 3 * under).rem_euclid(apart) < most) {
                on.dot(x, SEA + under, light.ink());
            }
        }
    }

    /// The ground, with nothing in it that is under the sand.
    pub fn bed(&self, on: &mut Picture, light: Light) {
        on.fill(0, GROUND + 1, on.width, on.height - GROUND - 1, light.sky());
        let mut sand = Picture::new(on.width, on.height);
        // It bends to and fro by 1.3 in a second.
        lower(&mut sand, |sand| ground(sand, self.turn(5.0) / 1.3, &[(8, 12)]));
        for (x, y) in sand.places().filter(|(x, y)| sand.is_dark(*x, *y)) {
            on.dot(x, y, light.ink());
        }
    }

    /// Both of them, when nothing comes out of the sand.
    pub fn sea(&self, on: &mut Picture, light: Light) {
        self.deep(on, light);
        self.bed(on, light);
    }

    /// The surface, which goes around all that is in the water. It is drawn last, and the next picture begins with nobody.
    pub fn surface(&self, on: &mut Picture) {
        self.parted.take().unwrap_or(self.water).cut(on);
    }
}

/// Draws what stands at the bottom of a wide picture on the ground of this one.
pub fn lower(on: &mut Picture, draw: impl FnOnce(&mut Picture)) {
    from_row(on, GROUND - BED, draw);
}

/// The same for what comes up out of the sand. It is so many dots tall, and `there` goes from 0 to 1.
pub fn dug(on: &mut Picture, tall: f32, there: f32, draw: impl FnOnce(&mut Picture)) {
    if there > 0.0 {
        from_row(on, GROUND - BED + ((1.0 - there) * tall).round() as i32, draw);
    }
}

/// Draws with this row as the first one.
pub fn from_row(on: &mut Picture, down: i32, draw: impl FnOnce(&mut Picture)) {
    let mut part = Picture::new(on.width, on.height - down);
    for (x, y) in part.places().filter(|(x, y)| on.is_dark(*x, y + down)) {
        part.dot(x, y, Ink::Dark);
    }
    draw(&mut part);
    on.put(&part, down);
}

/// Draws only in these rows.
pub fn within(on: &mut Picture, rows: Range<i32>, draw: impl FnOnce(&mut Picture)) {
    let mut other = on.clone();
    draw(&mut other);
    for (x, y) in on.places().filter(|(_, y)| rows.contains(y)) {
        on.dot(x, y, if other.is_dark(x, y) { Ink::Dark } else { Ink::Light });
    }
}

/// Draws lying down, and puts it up with its right side at the top. The right side of what is drawn is at this place, and
/// what is drawn there goes down from it. `draw` gets the place in its own picture.
pub fn upended(on: &mut Picture, (x, y): Point, goes_up: bool, draw: impl FnOnce(&mut Picture, Point)) {
    let side = on.height;
    let mut lying = Picture::new(side, on.width);
    let back = lying.clone();
    let along = if goes_up { side as f32 - y } else { y };
    draw(&mut lying, (along, x));
    // What it hides is not known, so a light dot inside of its outline is found from outside.
    let outside = outside(&lying);
    for (one, (from, aside)) in back.places().enumerate() {
        if !outside[one] {
            let row = if goes_up { side - 1 - from } else { from };
            on.dot(aside, row, if lying.is_dark(from, aside) { Ink::Dark } else { Ink::Light });
        }
    }
}

/// Which of its places are light and reach the edge of the picture.
fn outside(picture: &Picture) -> Vec<bool> {
    let mut seen = vec![false; (picture.width * picture.height) as usize];
    let mut next: Vec<(i32, i32)> = picture
        .places()
        .filter(|(x, y)| *x == 0 || *y == 0 || *x == picture.width - 1 || *y == picture.height - 1)
        .collect();
    while let Some((x, y)) = next.pop() {
        if !(0..picture.width).contains(&x) || !(0..picture.height).contains(&y) || picture.is_dark(x, y) {
            continue;
        }
        let at = (y * picture.width + x) as usize;
        if !seen[at] {
            seen[at] = true;
            next.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
    }
    seen
}

/// How long it takes a run for a leap, how long it flies, and how long it needs to come back.
pub const RUNS: f32 = 0.5;
pub const FLIES: f32 = 1.5;
pub const TURNS: f32 = 1.3;
/// All of a leap from home until it is there again.
pub const LEAPS: f32 = RUNS + FLIES + TURNS;

/// Straight up out of the water, over at the top, and straight down. `top` is the row of its middle there.
pub fn flies(part: f32, top: f32) -> Dolphin {
    const DEEP: f32 = 93.0;
    let over = 4.0 * part * (1.0 - part);
    let heading = 86.0 - 172.0 * eased(0.2, 0.8, part);
    let tail = 20.0 * ((part * 1.5 + 0.25) * TAU).sin();
    let at = (20.0 + 26.0 * part, DEEP - (DEEP - top) * over);
    Dolphin { at, heading, bend: 20.0 + 40.0 * over, tail, nod: 0.0, fin: 25.0, eye: Eye::Glad, size: 50.0, ..HOME }
}

/// From one pose to another.
pub fn between(from: Dolphin, to: Dolphin, part: f32) -> Dolphin {
    crate::motion::poses(&[(0.0, from), (1.0, to)], part)
}

/// Head first along the ground, and up again: all the way around, and never backwards.
pub fn turns_under(from: Dolphin, to: Dolphin, part: f32) -> Dolphin {
    let way = eased(0.0, 1.0, part) * 0.65 + (1.0 - (1.0 - part).powi(2)) * 0.35;
    let along = |from: f32, over: f32, to: f32| {
        let left = 1.0 - way;
        from * left * left + 2.0 * over * left * way + to * way * way
    };
    let at = (along(from.at.0, 38.0, to.at.0), along(from.at.1, 115.0, to.at.1));
    let bent = 4.0 * way * (1.0 - way);
    let mix = |from: f32, to: f32| from + (to - from) * way;
    Dolphin {
        at,
        size: mix(from.size, to.size),
        heading: mix(from.heading, to.heading),
        bend: mix(from.bend, to.bend) - 62.0 * bent,
        tail: mix(from.tail, to.tail) + 16.0 * (2.0 * part * TAU).sin() * bent,
        nod: mix(from.nod, to.nod),
        fin: mix(from.fin, to.fin),
        ..from
    }
}

/// From home up to this row, and home again.
pub fn leaps(time: f32, top: f32) -> Dolphin {
    if time < RUNS {
        between(HOME, Dolphin { eye: Eye::Open, ..flies(0.0, top) }, time.max(0.0) / RUNS)
    } else if time < RUNS + FLIES {
        flies((time - RUNS) / FLIES, top)
    } else if time < LEAPS {
        turns_under(flies(1.0, top), HOME, (time - RUNS - FLIES) / TURNS)
    } else {
        HOME.with(Eye::Glad)
    }
}

/// A bubble on its way up from here, which is gone at the surface.
pub fn breath(on: &mut Picture, (x, y): Point, age: f32, radius: f32) {
    let row = y - 24.0 * age;
    if age > 0.0 && row > SEA as f32 + radius {
        bubble(on, (x + (age * 6.0 + x).sin() * 2.0, row), radius);
    }
}

/// Several of them, one after the other, as when it breathes out under water.
pub fn breathes(on: &mut Picture, (x, y): Point, age: f32) {
    for (one, radius) in [1.6, 0.0, 2.4, 1.2, 0.0].into_iter().enumerate() {
        breath(on, (x + 3.0 * (one % 3) as f32 - 3.0, y), age - 0.18 * one as f32, radius);
    }
}

/// The night comes over all of it from one corner, and the day comes back from the horizon. `scene` draws both of them. The
/// four moments are when each begins and ends.
pub fn night(on: &mut Picture, time: f32, turns: [f32; 4], scene: impl Fn(&mut Picture, Light)) {
    let (dusk, dawn) = (eased(turns[0], turns[1], time), eased(turns[2], turns[3], time));
    if dusk <= 0.0 || dawn >= 1.0 {
        return scene(on, Light::Day);
    }
    let is_night = |place: Point| {
        distance(place, (110.0, -40.0)) < 60.0 + 142.0 * dusk && distance(place, (52.0, SEA as f32 + 4.0)) > 86.0 * dawn
    };
    scene(on, Light::Night);
    if dusk < 1.0 || dawn > 0.0 {
        let mut day = Picture::new(on.width, on.height);
        scene(&mut day, Light::Day);
        for (x, y) in day.places().filter(|(x, y)| !is_night((*x as f32 + 0.5, *y as f32 + 0.5))) {
            on.dot(x, y, if day.is_dark(x, y) { Ink::Dark } else { Ink::Light });
        }
    }
}

/// A sky with stars, of which a few come and go, and dark water under it. By day there is nothing in it.
pub fn sky(on: &mut Picture, light: Light, time: f32) {
    const STARS: [(i32, i32); 11] =
        [(5, 16), (17, 30), (28, 13), (9, 44), (39, 24), (50, 14), (59, 33), (47, 41), (55, 51), (22, 20), (61, 20)];
    if light == Light::Day {
        return;
    }
    on.fill(0, 0, on.width, on.height, Ink::Dark);
    for (one, (x, y)) in (0..).zip(STARS) {
        on.dot(x, y, Ink::Light);
        if one % 3 == 0 && (time * 0.8 + one as f32 * 0.37).fract() < 0.18 {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                on.dot(x + dx, y + dy, Ink::Light);
            }
        }
    }
}
