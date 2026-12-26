// SPDX-License-Identifier: GPL-3.0-only

//! The rules, which are those of Momentum's game: how a bird falls and flaps, how far apart the pipes are, and how
//! close each bird may get to them.

#[cfg(test)]
mod tests;

use oxiflipper_arcade::Went;

/// How thick a pipe is.
pub const PIPE: i32 = 10;

const FLAP: f32 = -1.1;
const GRAVITY: f32 = 0.15;
/// From one pipe to the next.
const APART: i32 = 46;
/// There are never more than this many between the two ends of the field.
const PIPES: usize = 4;

/// What the person sees ahead, and how high it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Field {
    pub width: i32,
    pub height: i32,
    /// Where the bird is, from the left. The pipes come to it.
    pub place: i32,
    /// Where a flight begins.
    start: i32,
    /// No gap begins higher than this, because the points are there.
    top: i32,
    /// How much higher or lower than the last one the next gap can be.
    reach: i32,
}

/// Momentum's, where a gap can be anywhere.
pub const WIDE: Field = Field { width: 128, height: 64, place: 15, start: 32, top: 1, reach: 64 };
/// Twice as high, over a strip of ground. A bird climbs one dot in each step, so a gap at the other end of it would be
/// out of reach.
pub const TALL: Field = Field { width: 64, height: 120, place: 10, start: 52, top: 20, reach: 32 };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bird {
    Flappy,
    Yappy,
    Ghost,
}

/// What a bird needs, in dots from its corner.
struct Body {
    height: i32,
    /// What may not touch a pipe: from the left, from the top, and its size.
    left: i32,
    top: i32,
    width: i32,
    depth: i32,
    /// Between the two halves of a pipe.
    gap: i32,
    /// How far into a pipe it still goes well, over and under it.
    grace: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pipe {
    pub x: i32,
    /// Where the gap begins.
    pub gap: i32,
}

pub struct Flight {
    pub bird: Bird,
    pub field: Field,
    pub height: i32,
    /// Down is more than zero.
    pub speed: f32,
    pub pipes: [Option<Pipe>; PIPES],
    pub points: u32,
    /// In dots.
    pub flown: u32,
}

impl Bird {
    pub const fn next(self) -> Self {
        match self {
            Self::Flappy => Self::Yappy,
            Self::Yappy => Self::Ghost,
            Self::Ghost => Self::Flappy,
        }
    }

    const fn body(self) -> Body {
        match self {
            Self::Flappy => Body { height: 15, left: 2, top: 2, width: 6, depth: 11, gap: 24, grace: 0 },
            Self::Yappy => Body { height: 22, left: 4, top: 4, width: 8, depth: 14, gap: 32, grace: 2 },
            Self::Ghost => Body { height: 19, left: 4, top: 4, width: 10, depth: 11, gap: 29, grace: 2 },
        }
    }

    pub const fn gap(self) -> i32 {
        self.body().gap
    }
}

impl Flight {
    pub const fn new(bird: Bird) -> Self {
        Self { bird, field: WIDE, height: WIDE.start, speed: 0.0, pipes: [None; PIPES], points: 0, flown: 0 }
    }

    /// The device was turned. The flight goes on in the middle of the other field, with no pipes yet.
    pub fn fit(&mut self, field: Field) {
        if field != self.field {
            (self.field, self.height, self.speed, self.pipes) = (field, field.start, 0.0, [None; PIPES]);
        }
    }

    pub const fn flap(&mut self) {
        self.speed = FLAP;
    }

    /// `chance` gives one of the numbers from 0 to one less than this, for where the gap of a new pipe is.
    pub fn step(&mut self, mut chance: impl FnMut(u32) -> u32) -> Went {
        let (body, field) = (self.bird.body(), self.field);
        self.flown = self.flown.wrapping_add(1);
        self.speed += GRAVITY;
        // Only whole dots are kept, so it is slower on its way down than on its way up.
        self.height = (self.height as f32 + self.speed) as i32;
        if self.height as f32 + self.speed <= 0.0 || self.height > field.height - body.height {
            return Went::Over;
        }
        let comes = field.width + PIPE + 1;
        let last = self.pipes.iter().flatten().max_by_key(|pipe| pipe.x).copied();
        if last.is_none_or(|last| last.x == comes - APART) {
            let near = last.map_or(field.start, |last| last.gap);
            let (highest, lowest) =
                (field.top.max(near - field.reach), (field.height - body.gap).min(near + field.reach));
            let gap = highest + chance((lowest - highest + 1) as u32) as i32;
            if let Some(free) = self.pipes.iter_mut().find(|pipe| pipe.is_none()) {
                *free = Some(Pipe { x: comes, gap });
            }
        }
        let mut went = Went::On;
        for place in &mut self.pipes {
            let Some(pipe) = place else { continue };
            pipe.x -= 1;
            // It is behind the bird now.
            if pipe.x + PIPE == field.place {
                self.points += 1;
            }
            if body.touches(field.place, self.height, *pipe) {
                went = Went::Over;
            }
            if pipe.x < -PIPE {
                *place = None;
            }
        }
        went
    }
}

impl Body {
    const fn touches(&self, place: i32, height: i32, pipe: Pipe) -> bool {
        let (left, top) = (place + self.left, height + self.top);
        let is_beside = left + self.width < pipe.x + 1 || left > pipe.x + PIPE - 1;
        !is_beside && (top < pipe.gap + self.grace || top + self.depth > pipe.gap + self.gap - self.grace)
    }
}
