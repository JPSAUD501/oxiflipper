// SPDX-License-Identifier: GPL-3.0-only AND MIT

//! The rules, which are those of Momentum's game: how the yaps move and shoot, what a shot hits, and what a barrier
//! stops. A step is 30 ms.

#[cfg(test)]
mod tests;

use oxiflipper_arcade::Went;

const YAPS: usize = 12;
const POINTS: u32 = 10;
/// In a step, up or down.
const SHOT: i32 = 2;
/// How far the yaps come down at an edge.
const DOWN: i32 = 5;
/// Steps from one move of the yaps to the next, and from one of their shots to the next, in the first wave.
const MOVES: u32 = 20;
const SHOOTS: u32 = 30;
/// From the place of a barrier to its left end and over its right one.
pub const BARRIER: (i32, i32) = (-3, 7);

/// Where things are, in dots. The place of a yap is 2 to the right and 4 down from the corner of its picture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub height: i32,
    pub columns: i32,
    /// From one yap to the next in its row. One row is 10 from the next.
    pub apart: i32,
    pub first: (i32, i32),
    /// Where a yap turns.
    pub edges: (i32, i32),
    pub barriers: i32,
    /// The first one, and from it to the next.
    pub barrier: (i32, i32),
    pub barrier_y: i32,
    pub ship_y: i32,
    pub ship_last: i32,
    /// Where a shot leaves the ship, from its left end.
    pub muzzle: i32,
    /// Where a shot leaves a yap, from its place.
    pub mouth: (i32, i32),
}

pub const WIDE: Shape = Shape {
    height: 64,
    columns: 6,
    apart: 21,
    first: (10, 13),
    edges: (2, 121),
    barriers: 5,
    barrier: (12, 25),
    barrier_y: 50,
    ship_y: 55,
    ship_last: 118,
    muzzle: 4,
    mouth: (0, 2),
};
/// As many yaps, as far from the ship, in a formation that has as much room at its sides.
pub const TALL: Shape = Shape {
    height: 128,
    columns: 3,
    apart: 18,
    first: (11, 57),
    edges: (2, 57),
    barriers: 3,
    barrier: (9, 21),
    barrier_y: 114,
    ship_y: 119,
    ship_last: 54,
    ..WIDE
};

type Place = (i32, i32);

pub struct Invaders {
    pub shape: Shape,
    /// The left end of it.
    pub ship: i32,
    alive: [bool; YAPS],
    /// How far the yaps came from where they began.
    offset: Place,
    /// -1 or 1.
    way: i32,
    /// Steps since the yaps moved, and since one shot.
    moved: u32,
    shot: u32,
    barriers: [bool; 5],
    /// Of the ship.
    pub shots: [Option<Place>; 10],
    /// Of the yaps. The corner of its four by eight dots.
    pub bolts: [Option<Place>; 10],
    pub wave: u32,
    pub score: u32,
    pub steps: u32,
}

impl Shape {
    fn yap(&self, index: usize, offset: Place) -> Place {
        let index = index as i32;
        (
            self.first.0 + index % self.columns * self.apart + offset.0,
            self.first.1 + index / self.columns * 10 + offset.1,
        )
    }

    pub const fn middle(&self) -> i32 {
        (self.ship_last + 1) / 2
    }
}

const fn is_near(one: Place, other: Place, across: i32, down: i32) -> bool {
    (one.0 - other.0).abs() < across && (one.1 - other.1).abs() < down
}

impl Invaders {
    pub const fn new(shape: Shape) -> Self {
        Self {
            shape,
            ship: shape.middle(),
            alive: [true; YAPS],
            offset: (0, 0),
            way: 1,
            moved: 0,
            shot: 0,
            barriers: [true; 5],
            shots: [None; 10],
            bolts: [None; 10],
            wave: 1,
            score: 0,
            steps: 0,
        }
    }

    pub fn yaps(&self) -> impl Iterator<Item = (usize, Place)> {
        (0..YAPS).filter(|yap| self.alive[*yap]).map(|yap| (yap, self.shape.yap(yap, self.offset)))
    }

    pub fn barriers(&self) -> impl Iterator<Item = (usize, Place)> {
        let Shape { barriers, barrier: (first, apart), barrier_y, .. } = self.shape;
        let there = self.barriers.into_iter().enumerate().take(barriers as usize).filter(|(_, is_there)| *is_there);
        there.map(move |(at, _)| (at, (first + at as i32 * apart, barrier_y)))
    }

    /// The device was turned. The wave begins again in the new shape, with the yaps and barriers that were left.
    pub fn fit(&mut self, shape: Shape) {
        if shape != self.shape {
            (self.shape, self.ship, self.offset, self.way) = (shape, shape.middle(), (0, 0), 1);
            (self.shots, self.bolts) = ([None; 10], [None; 10]);
        }
    }

    pub fn shoot(&mut self) {
        if let Some(free) = self.shots.iter_mut().find(|shot| shot.is_none()) {
            *free = Some((self.ship + self.shape.muzzle, self.shape.ship_y));
        }
    }

    /// Each wave moves and shoots more often than the one before it, up to the eighth.
    fn pace(&self, first: u32, less: u32, least: u32) -> u32 {
        first.saturating_sub(less * (self.wave - 1)).max(least)
    }

    /// `chance` gives one of the numbers from 0 to one less than this.
    pub fn step(&mut self, way: i32, chance: impl FnMut(u32) -> u32) -> Went {
        self.steps = self.steps.wrapping_add(1);
        self.ship = (self.ship + way).clamp(0, self.shape.ship_last);
        for shot in &mut self.shots {
            *shot = shot.map(|(x, y)| (x, y - SHOT)).filter(|(_, y)| *y >= 0);
        }
        self.shot += 1;
        if self.shot >= self.pace(SHOOTS, 3, 12) {
            self.shot = 0;
            self.shoot_back(chance);
        }
        let ship = (self.ship, self.shape.ship_y);
        // One that is as low as the ship cannot be shot any more. In Momentum it goes past, and the game has no end.
        if self.yaps().any(|(_, yap)| is_near(yap, ship, 10, 10) || yap.1 + 4 > ship.1) {
            return Went::Over;
        }
        for bolt in &mut self.bolts {
            *bolt = bolt.map(|(x, y)| (x, y + SHOT)).filter(|(_, y)| *y <= self.shape.height);
        }
        if self.yaps().next().is_none() {
            (self.alive, self.offset) = ([true; YAPS], (0, 0));
            self.wave += 1;
        }
        self.moved += 1;
        if self.moved >= self.pace(MOVES, 2, 6) {
            self.moved = 0;
            self.advance();
        }
        self.collide()
    }

    fn shoot_back(&mut self, mut chance: impl FnMut(u32) -> u32) {
        let count = self.yaps().count();
        if count == 0 {
            return;
        }
        let who = self.yaps().nth(chance(count as u32) as usize);
        let free = self.bolts.iter_mut().find(|bolt| bolt.is_none());
        if let (Some((_, (x, y))), Some(free)) = (who, free) {
            *free = Some((x + self.shape.mouth.0, y + self.shape.mouth.1));
        }
    }

    fn advance(&mut self) {
        let (left, right) = self.shape.edges;
        let is_at_edge = self.yaps().any(|(_, (x, _))| if self.way < 0 { x <= left } else { x >= right });
        if is_at_edge {
            self.way = -self.way;
            self.offset.1 += DOWN;
        }
        self.offset.0 += self.way;
    }

    fn collide(&mut self) -> Went {
        let mut went = Went::On;
        for at in 0..self.shots.len() {
            let Some(shot) = self.shots[at] else { continue };
            let yap = self.yaps().find(|(_, (x, y))| is_near(shot, (x + 2, *y), 5, 5)).map(|(yap, _)| yap);
            if let Some(yap) = yap {
                (self.shots[at], self.alive[yap]) = (None, false);
                self.score += POINTS;
                went = Went::Hit;
                continue;
            }
            let meets = |(x, y): Place| (x + BARRIER.0..x + BARRIER.1).contains(&shot.0) && (shot.1 - y).abs() < 3;
            let barrier = self.barriers().find(|(_, barrier)| meets(*barrier)).map(|(barrier, _)| barrier);
            if let Some(barrier) = barrier {
                (self.shots[at], self.barriers[barrier]) = (None, false);
            }
        }
        for yap in 0..YAPS {
            let place = self.shape.yap(yap, self.offset);
            let barrier = self.barriers().find(|(_, barrier)| is_near(place, *barrier, 10, 10)).map(|(at, _)| at);
            if let (true, Some(barrier)) = (self.alive[yap], barrier) {
                (self.alive[yap], self.barriers[barrier]) = (false, false);
            }
        }
        let middle = (self.ship + 5, self.shape.ship_y + 5);
        if self.bolts.into_iter().flatten().any(|(x, y)| is_near((x + 2, y + 4), middle, 3, 3)) {
            return Went::Over;
        }
        for at in 0..self.bolts.len() {
            let Some((x, y)) = self.bolts[at] else { continue };
            // A barrier takes any number of these.
            if self.barriers().any(|(_, (left, top))| (x - left).abs() < 7 && y + 8 >= top && y <= top + 3) {
                self.bolts[at] = None;
            }
        }
        went
    }
}
