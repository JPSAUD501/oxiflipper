// SPDX-License-Identifier: GPL-3.0-only AND MIT

//! The planets, and what flies among them. The numbers are those of Momentum's app. Space is always as wide and as high
//! as the display is in landscape.

use oxiflipper_design::{HEIGHT, WIDTH};
use oxiflipper_kit::Random;

use crate::options::Options;

const PLANETS: usize = 8;
/// More asteroids or pieces than these do not come. There is no memory without an end.
const ROCKS: usize = 32;
const PIECES: usize = 200;

/// Seconds in a tick. Momentum's app counts one sixtieth, whatever time it was.
const TICK: f32 = 1.0 / 60.0;
/// Ticks between two pictures.
pub const TICKS: u32 = 2;
const PICTURES: u16 = 60 / TICKS as u16;

/// How far from its middle an asteroid goes. A planet has its own.
const ROCK: f32 = 2.0;
/// Dots in a second on each axis, for the first speed.
const SPEEDS: (u32, u32) = (5, 50);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vector {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Planet {
    pub place: Vector,
    pub radius: i32,
}

/// An asteroid, or a piece of one.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub place: Vector,
    pub speed: Vector,
}

pub struct Space {
    pub planets: [Option<Planet>; PLANETS],
    pub rocks: [Option<Body>; ROCKS],
    pub pieces: [Option<Body>; PIECES],
    /// For how many pictures more each dot is part of a trail.
    trail: [[u8; WIDTH]; HEIGHT],
    /// How far the grid went, in dots.
    pub grid: f32,
    /// Ticks since the last asteroid came.
    waited: u32,
}

/// The core library has no root for these numbers. This one is right to a few hundredths of a dot, or better.
fn root(square: f32) -> f32 {
    const SCALE: f32 = 1024.0;
    ((square * (SCALE * SCALE)) as u64).isqrt() as f32 / SCALE
}

impl Vector {
    fn plus(self, other: Self, times: f32) -> Self {
        Self { x: self.x + other.x * times, y: self.y + other.y * times }
    }

    /// From here to there.
    fn to(self, other: Self) -> Self {
        other.plus(self, -1.0)
    }

    fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    fn times(self, times: f32) -> Self {
        Self { x: self.x * times, y: self.y * times }
    }
}

impl Planet {
    fn is_hit(&self, place: Vector) -> bool {
        let reach = self.radius as f32 + ROCK;
        self.place.to(place).square() <= reach * reach
    }

    fn pull(&self, place: Vector, gravity: f32) -> Vector {
        let way = place.to(self.place);
        let square = way.square();
        let radius = self.radius as f32;
        if square > 0.0 { way.times(gravity * 100.0 * radius * radius / (square * root(square))) } else { way }
    }
}

impl Space {
    /// It has no planets either.
    pub const EMPTY: Self =
        Self { planets: [None; _], rocks: [None; _], pieces: [None; _], trail: [[0; _]; _], grid: 0.0, waited: 0 };

    /// Everything but the planets is as in the beginning again.
    pub fn clear(&mut self) {
        self.rocks.fill(None);
        self.pieces.fill(None);
        self.trail.as_flattened_mut().fill(0);
        (self.grid, self.waited) = (0.0, 0);
    }

    /// Each planet has a part of the width for itself, and any height.
    pub fn place_planets(&mut self, options: &Options, random: &mut Random) {
        let count = usize::from(options.planets.get());
        let part = WIDTH as f32 / count as f32;
        for (at, planet) in self.planets.iter_mut().enumerate() {
            let place = Vector { x: (at as f32 + 0.5) * part, y: (6 + random.below(53)) as f32 };
            *planet = (at < count).then_some(Planet { place, radius: 2 + random.below(2) as i32 });
        }
    }

    /// Everything until the next picture.
    pub fn step(&mut self, options: &Options, random: &mut Random) {
        self.trail.iter_mut().flatten().for_each(|left| *left = left.saturating_sub(1));
        for _ in 0..TICKS {
            self.grid = (self.grid + f32::from(options.grid_speed.get()) * TICK) % f32::from(options.spacing.get());
            self.waited += 1;
            if self.waited >= u32::from(options.interval.get()) * 6 {
                self.waited = 0;
                self.launch(options, random);
            }
            self.tick(options, random);
        }
    }

    /// An asteroid comes in from one of the four sides.
    fn launch(&mut self, options: &Options, random: &mut Random) {
        let mut speed = || (options.speed.get() as u32 * (SPEEDS.0 + random.below(SPEEDS.1 - SPEEDS.0 + 1))) as f32;
        let (mut x, mut y) = (speed(), speed());
        let (mut either, far) = (|speed: f32| if random.below(2) == 0 { speed } else { -speed }, ROCK);
        (x, y) = (either(x), either(y));
        let place = Vector { x: random.below(WIDTH as u32) as f32, y: random.below(HEIGHT as u32) as f32 };
        let (place, speed) = match random.below(4) {
            0 => (Vector { x: -far, ..place }, Vector { x: x.abs(), y }),
            1 => (Vector { x: WIDTH as f32 + far, ..place }, Vector { x: -x.abs(), y }),
            2 => (Vector { y: -far, ..place }, Vector { x, y: y.abs() }),
            _ => (Vector { y: HEIGHT as f32 + far, ..place }, Vector { x, y: -y.abs() }),
        };
        if let Some(free) = self.rocks.iter_mut().find(|rock| rock.is_none()) {
            *free = Some(Body { place, speed });
        }
    }

    pub fn tick(&mut self, options: &Options, random: &mut Random) {
        for at in 0..ROCKS {
            let Some(rock) = self.rocks[at] else { continue };
            if self.is_hit(rock.place) {
                self.rocks[at] = None;
                self.shatter(rock, options, random);
                continue;
            }
            let reach = 2.0 * ROCK;
            let is_close = |other: &Body| rock.place.to(other.place).square() <= reach * reach;
            let mut others = (0..ROCKS).filter(|other| *other != at);
            if let Some(other) = others.find(|other| self.rocks[*other].as_ref().is_some_and(is_close)) {
                self.rocks[at] = None;
                self.shatter(rock, options, random);
                if let Some(other) = self.rocks[other].take() {
                    self.shatter(other, options, random);
                }
                continue;
            }
            let rock = self.fall(rock, options);
            let is_in_sight = (-(WIDTH as f32)..=2.0 * WIDTH as f32).contains(&rock.place.x)
                && (-(HEIGHT as f32)..=2.0 * HEIGHT as f32).contains(&rock.place.y);
            self.rocks[at] = is_in_sight.then_some(rock);
            self.leave_trail(rock.place, options);
        }

        for at in 0..PIECES {
            let Some(piece) = self.pieces[at] else { continue };
            let place = piece.place.plus(piece.speed, TICK);
            let is_in = (0.0..=WIDTH as f32).contains(&place.x) && (0.0..=HEIGHT as f32).contains(&place.y);
            self.pieces[at] = (is_in && !self.is_hit(place)).then_some(Body { place, ..piece });
        }
    }

    fn is_hit(&self, place: Vector) -> bool {
        self.planets.iter().flatten().any(|planet| planet.is_hit(place))
    }

    /// Where the planets take it in a tick.
    fn fall(&self, rock: Body, options: &Options) -> Body {
        let gravity = f32::from(options.gravity.get());
        let mut speed = rock.speed;
        for planet in self.planets.iter().flatten() {
            speed = speed.plus(planet.pull(rock.place, gravity), TICK);
        }
        // Momentum's app holds all of them to the one for 2, so that 3, 4 and 5 look like it.
        let most = (25.0 * f32::from(options.speed.get())).max(SPEEDS.1 as f32);
        if speed.square() > most * most {
            speed = speed.times(most / root(speed.square()));
        }
        Body { place: rock.place.plus(speed, TICK), speed }
    }

    fn leave_trail(&mut self, place: Vector, options: &Options) {
        let Vector { x, y } = place;
        if x >= 0.0
            && y >= 0.0
            && let Some(left) = self.trail.get_mut(y as usize).and_then(|row| row.get_mut(x as usize))
        {
            *left = (options.trail.get() * PICTURES) as u8;
        }
    }

    /// The pieces go anywhere, as fast as it was.
    fn shatter(&mut self, rock: Body, options: &Options, random: &mut Random) {
        let speed = root(rock.speed.square());
        let free = self.pieces.iter_mut().filter(|piece| piece.is_none());
        for piece in free.take(options.debris.get().into()) {
            let mut side = || random.below(2_001) as f32 - 1_000.0;
            let way = Vector { x: side(), y: side() };
            // One that goes nowhere would never go away.
            let way = if way.square() < 1.0 { Vector { x: 1.0, y: 0.0 } } else { way };
            *piece = Some(Body { speed: way.times(speed / root(way.square())), ..rock });
        }
    }

    /// Every dot that is part of a trail.
    pub fn trails(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let rows = (0..).zip(&self.trail);
        rows.flat_map(|(y, row)| (0..).zip(row).filter(|(_, left)| **left > 0).map(move |(x, _)| (x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(text: &str) -> Vec<f32> {
        text.split(' ').map(|word| word.parse().expect("a number")).collect()
    }

    /// An asteroid of Momentum's app goes the same way among the same planets, and is gone at the same time.
    #[test]
    fn an_asteroid_falls_as_in_momentum() {
        let golden = oxiflipper_golden::open("apps/fzspground");
        for case in golden.cases().iter().filter(|case| case.find("way").is_some()) {
            let mut options = Options::FIRST;
            options.gravity.set(case.get("gravity").parse().expect("a number"));
            options.debris.set(0);
            let mut random = Random::new(1);
            let mut space = Space::EMPTY;
            for (place, planet) in space.planets.iter_mut().zip(case.get("planets").split(", ").map(numbers)) {
                let [x, y, radius] = planet[..] else { panic!("{}", case.name()) };
                *place = Some(Planet { place: Vector { x, y }, radius: radius as i32 });
            }
            let [x, y, across, down] = numbers(case.get("asteroid"))[..] else { panic!("{}", case.name()) };
            space.rocks[0] = Some(Body { place: Vector { x, y }, speed: Vector { x: across, y: down } });

            // Where it is after each ten ticks, and then after how many it was gone.
            for (at, place) in case.get("way").split(", ").map(numbers).enumerate() {
                (0..10).for_each(|_| space.tick(&options, &mut random));
                let rock = space.rocks[0].unwrap_or_else(|| panic!("{} is gone at {at}", case.name()));
                let off = rock.place.to(Vector { x: place[0], y: place[1] });
                assert!(off.square() < 0.25, "{}, {at}: {:?} and not {place:?}", case.name(), rock.place);
            }
            if let Some(ticks) = case.find("gone") {
                let before = 10 * case.get("way").split(", ").count();
                let mut after = before;
                while space.rocks[0].is_some() {
                    space.tick(&options, &mut random);
                    after += 1;
                }
                let ticks = ticks.parse::<usize>().expect("a number");
                assert!(after.abs_diff(ticks) <= 1, "{}: after {after} and not {ticks}", case.name());
            }
        }
    }

    #[test]
    fn two_asteroids_that_meet_both_break() {
        let options = Options::FIRST;
        let mut random = Random::new(1);
        let mut space = Space::EMPTY;
        let rock = |x: f32, speed: f32| Body { place: Vector { x, y: 30.0 }, speed: Vector { x: speed, y: 0.0 } };
        (space.rocks[3], space.rocks[7]) = (Some(rock(40.0, 20.0)), Some(rock(60.0, -20.0)));
        for _ in 0..30 {
            space.tick(&options, &mut random);
        }
        assert!(space.rocks.iter().all(Option::is_none));
        assert_eq!(space.pieces.iter().flatten().count(), 20);
    }
}
