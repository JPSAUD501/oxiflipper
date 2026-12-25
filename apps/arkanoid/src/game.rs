// SPDX-License-Identifier: GPL-3.0-only

//! The rules, which are those of Momentum's game: how the ball moves at each speed, what it bounces off, and what a
//! brick is worth.

#[cfg(test)]
mod tests;

use oxiflipper_arcade::Went;

/// How long the wall is, and how thick, in bricks.
const LONG: i32 = 13;
const THICK: i32 = 4;
pub const PADDLE: i32 = 11;
/// How far the paddle goes in a step. In Momentum it jumps 8 dots for each press, which is too rough to aim with.
const STRIDE: i32 = 4;
pub const BALLS: u8 = 3;
pub const FASTEST: u32 = 3;

/// A field in dots, and the wall in it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub width: i32,
    /// The paddle is in the last row. A ball that is under it is lost.
    pub height: i32,
    pub columns: i32,
    pub rows: i32,
    /// From one brick to the next, along a row and down.
    pub length: i32,
    pub depth: i32,
}

/// With room at its side for what counts.
pub const WIDE: Shape = Shape { width: 91, height: 60, columns: LONG, rows: THICK, length: 7, depth: 6 };
/// The same wall, turned: each of its bricks is there.
pub const TALL: Shape = Shape { width: 60, height: 102, columns: THICK, rows: LONG, length: 15, depth: 4 };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ball {
    /// On the paddle, until the person throws it.
    Waiting,
    /// The corner of its two by two dots, and how it goes on.
    Flying { x: i32, y: i32, dx: i32, dy: i32 },
}

pub struct Arkanoid {
    pub shape: Shape,
    /// A bit for each brick that is still there.
    wall: u64,
    /// The left end of it.
    pub paddle: i32,
    pub ball: Ball,
    /// With the one that is flying.
    pub balls: u8,
    pub level: u32,
    pub score: u32,
    /// From 1 to 3.
    pub speed: u32,
    ticks: u32,
}

const WHOLE: u64 = (1 << (LONG * THICK)) - 1;

impl Shape {
    /// The bit of a brick, which is the same one after the wall is turned.
    const fn bit(self, column: i32, row: i32) -> u64 {
        1 << if self.columns == LONG { row * LONG + column } else { column * LONG + row }
    }

    /// All places for a brick, each with its bit.
    fn places(self) -> impl Iterator<Item = (i32, i32, u64)> {
        (0..self.rows).flat_map(move |row| (0..self.columns).map(move |column| (column, row, self.bit(column, row))))
    }
}

impl Arkanoid {
    pub const fn new(shape: Shape, speed: u32) -> Self {
        Self {
            shape,
            wall: WHOLE,
            paddle: (shape.width - PADDLE) / 2,
            ball: Ball::Waiting,
            balls: BALLS,
            level: 1,
            score: 0,
            speed,
            ticks: 0,
        }
    }

    /// The bricks that are left, by column and row.
    pub fn bricks(&self) -> impl Iterator<Item = (i32, i32)> {
        self.shape.places().filter(|(_, _, bit)| self.wall & bit != 0).map(|(column, row, _)| (column, row))
    }

    /// The device was turned. The ball is back on the paddle, because the place where it was is not there any more.
    pub fn fit(&mut self, shape: Shape) {
        if shape != self.shape {
            self.shape = shape;
            self.serve();
        }
    }

    fn serve(&mut self) {
        (self.paddle, self.ball) = ((self.shape.width - PADDLE) / 2, Ball::Waiting);
    }

    /// Lets the ball go. `side` is -1 or 1.
    pub fn throw(&mut self, side: i32) {
        if self.ball == Ball::Waiting {
            self.ball = Ball::Flying { x: self.paddle + 5, y: self.shape.height - 4, dx: side, dy: -1 };
        }
    }

    /// `side` gives -1 or 1, for a ball that would go straight up from the middle of the paddle.
    pub fn step(&mut self, way: i32, side: impl FnMut() -> i32) -> Went {
        self.paddle = (self.paddle + way * STRIDE).clamp(0, self.shape.width - PADDLE);
        self.ticks = self.ticks.wrapping_add(1);
        // The fastest ball moves each time, and the others leave some out.
        let rest = FASTEST + 1 - self.speed;
        if !self.ticks.is_multiple_of(rest) && !self.ticks.is_multiple_of(rest + 1) {
            return Went::On;
        }
        let Ball::Flying { x, y, dx, dy } = self.ball else { return Went::On };
        // A flat ball goes one dot and then two.
        let more = if dx.abs() == 2 && (self.ticks / rest).is_multiple_of(2) { dx / 2 } else { 0 };
        self.fly(x + dx.signum() + more, y + dy, dx, dy, side)
    }

    fn fly(&mut self, x: i32, y: i32, dx: i32, dy: i32, mut side: impl FnMut() -> i32) -> Went {
        let Shape { width, height, length, depth, .. } = self.shape;
        // Where it touches bricks, before it bounces off anything else.
        let (left, top) = (x, y);
        let (mut x, mut y, mut dx, mut dy) = (x, y, dx, dy);
        if y <= 0 {
            (y, dy) = (2, -dy);
        }
        if y >= height {
            self.balls -= 1;
            self.serve();
            return if self.balls == 0 { Went::Over } else { Went::On };
        }
        if x <= 0 {
            (x, dx) = (2, -dx);
        }
        if x >= width - 2 {
            (x, dx) = (width - 4, -dx);
        }
        // Only one that comes down. In Momentum one that the paddle met from the side bounces on it back and forth.
        let is_on_paddle = x + 1 >= self.paddle && x <= self.paddle + PADDLE + 1 && y + 2 >= height - 1;
        if is_on_paddle && dy > 0 {
            dy = -1;
            // The farther from the middle, the flatter it goes.
            dx = (x - (self.paddle + 6)) / 3;
            if dx == 0 {
                dx = side();
            }
        }
        let (mut is_hit, mut has_bounced) = (false, false);
        for (column, row, bit) in self.shape.places() {
            let (from, over) = (length * column, depth * row + 1);
            let (to, under) = (from + length, over + depth);
            let touches = top <= under && top + 2 >= over && left <= to && left + 2 >= from;
            if self.wall & bit == 0 || !touches {
                continue;
            }
            self.wall &= !bit;
            self.score += self.level;
            is_hit = true;
            // However many it hits at once, it bounces once.
            if has_bounced {
                continue;
            }
            if top + 2 > under || top < over {
                dy = -dy;
                y += dy;
                has_bounced = true;
            } else if left < from || left + 2 > to {
                dx = -dx;
                x += dx;
                has_bounced = true;
            }
        }
        self.ball = Ball::Flying { x, y, dx, dy };
        if self.wall == 0 {
            self.level += 1;
            self.wall = WHOLE;
            self.serve();
        }
        if is_hit { Went::Hit } else { Went::On }
    }
}
