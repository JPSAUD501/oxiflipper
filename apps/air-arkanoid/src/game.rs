// SPDX-License-Identifier: GPL-3.0-only

//! The rules, which are Momentum's: the paces, the angles and what bounces where. The field is all of the display, so
//! there is one for each way to hold the device.

/// Half of the ball. It is round, and this is what touches.
pub const RADIUS: f32 = 2.0;
/// How far the ball goes in a step, and a paddle that the arrows move.
const PACE: f32 = 2.0;
/// How thick the paddle is. Its middle is this much over the foot of the field.
const THICK: f32 = 3.0;

/// The wall as it is in landscape. In portrait its rows are the columns, so a wall stays the same when the device is
/// turned.
const COLUMNS: u32 = 9;
const ROWS: u32 = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape {
    pub width: f32,
    pub height: f32,
    /// How long a brick is. There is one dot between two of them.
    pub length: f32,
    pub depth: f32,
    /// Where the first column begins.
    left: f32,
    pub paddle: f32,
    is_tall: bool,
}

pub const WIDE: Shape =
    Shape { width: 128.0, height: 64.0, length: 13.0, depth: 5.0, left: 0.0, paddle: 30.0, is_tall: false };
pub const TALL: Shape =
    Shape { width: 64.0, height: 128.0, length: 9.0, depth: 5.0, left: 2.0, paddle: 18.0, is_tall: true };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ball {
    /// It is on the paddle.
    Waiting,
    Flying {
        x: f32,
        y: f32,
        right: f32,
        down: f32,
    },
}

/// What moves the paddle.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Steer {
    /// The arrows: -1, 0 or 1.
    By(i32),
    /// The tilt says where it is, from 0 at the left of the field to 1.
    To(f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    On,
    Brick,
    Paddle,
    Lost,
    Won,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Game {
    pub shape: Shape,
    /// A bit for each brick that is left.
    wall: u64,
    /// The middle of it.
    pub paddle: f32,
    pub ball: Ball,
    /// How many balls got past the paddle.
    pub lost: u32,
    /// In how many steps a ball flew.
    pub steps: u32,
}

impl Shape {
    /// Where the ball is while it waits on the paddle.
    pub const fn rest(&self) -> f32 {
        self.height - THICK - THICK / 2.0 - RADIUS
    }

    /// The left and the top of a brick, by its bit.
    fn brick(&self, at: u32) -> (f32, f32) {
        let (row, column) = (at / COLUMNS, at % COLUMNS);
        let (row, column) = if self.is_tall { (column, row) } else { (row, column) };
        (self.left + column as f32 * (self.length + 1.0), row as f32 * (self.depth + 1.0))
    }
}

impl Game {
    pub const fn new(shape: Shape) -> Self {
        let wall = (1 << (COLUMNS * ROWS)) - 1;
        Self { shape, wall, paddle: shape.width / 2.0, ball: Ball::Waiting, lost: 0, steps: 0 }
    }

    /// The person holds the device in another way now. The ball is back on the paddle, because where it was says
    /// nothing in the other field.
    pub fn fit(&mut self, shape: Shape) {
        if self.shape != shape {
            self.paddle = self.paddle / self.shape.width * shape.width;
            (self.shape, self.ball) = (shape, Ball::Waiting);
        }
    }

    pub const fn left(&self) -> u32 {
        self.wall.count_ones()
    }

    /// The left and the top of each brick that is there.
    pub fn bricks(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        standing(self.wall).map(|at| self.shape.brick(at))
    }

    /// Straight up.
    pub const fn throw(&mut self) {
        if let Ball::Waiting = self.ball {
            self.ball = Ball::Flying { x: self.paddle, y: self.shape.rest(), right: 0.0, down: -PACE };
        }
    }

    pub fn step(&mut self, steer: Steer) -> Went {
        let shape = self.shape;
        let half = shape.paddle / 2.0;
        let to = match steer {
            Steer::By(way) => self.paddle + way as f32 * PACE,
            Steer::To(part) => part * shape.width,
        };
        self.paddle = to.clamp(half, shape.width - half);
        let Ball::Flying { x, y, right, down } = &mut self.ball else { return Went::On };
        self.steps += 1;
        (*x, *y) = (*x + *right, *y + *down);
        if *x < RADIUS {
            (*x, *right) = (RADIUS, -*right);
        } else if *x > shape.width - RADIUS {
            (*x, *right) = (shape.width - RADIUS, -*right);
        } else if *y < RADIUS {
            (*y, *down) = (RADIUS, -*down);
        } else if *y > shape.height + RADIUS {
            (self.ball, self.lost) = (Ball::Waiting, self.lost + 1);
            return Went::Lost;
        }

        let left = self.paddle - half;
        if touches(*x, *y, (left, shape.height - THICK - THICK / 2.0), (shape.paddle, THICK)).is_some() {
            (*right, *down) = off_paddle((*x - left) / shape.paddle);
            return Went::Paddle;
        }

        // All that it touches go. It bounces once, off the closest one: in Momentum it bounces off each of them, so off
        // two it goes on as if there were none.
        let mut closest: Option<Touch> = None;
        for at in standing(self.wall) {
            let Some(touch) = touches(*x, *y, shape.brick(at), (shape.length, shape.depth)) else { continue };
            self.wall &= !(1 << at);
            if closest.is_none_or(|closest| touch.far < closest.far) {
                closest = Some(touch);
            }
        }
        match closest {
            None => return Went::On,
            Some(Touch { is_flat: true, .. }) => *down = -*down,
            Some(_) => *right = -*right,
        }
        if self.wall == 0 { Went::Won } else { Went::Brick }
    }
}

/// The bits that are there.
fn standing(wall: u64) -> impl Iterator<Item = u32> {
    (0..COLUMNS * ROWS).filter(move |at| wall >> at & 1 == 1)
}

#[derive(Clone, Copy)]
struct Touch {
    /// How far the middle of the ball is, squared.
    far: f32,
    /// It is over or under the thing more than beside it.
    is_flat: bool,
}

/// Whether the ball touches a thing with this left and top, and this size.
fn touches(x: f32, y: f32, (left, top): (f32, f32), (width, height): (f32, f32)) -> Option<Touch> {
    let across = x - x.clamp(left, left + width);
    let along = y - y.clamp(top, top + height);
    let far = across * across + along * along;
    (far < RADIUS * RADIUS).then_some(Touch { far, is_flat: across.abs() < along.abs() })
}

/// Where the ball goes from this part of the paddle, from 0 at its left to 1: 45 degrees to the left, over straight up,
/// to 45 to the right.
fn off_paddle(part: f32) -> (f32, f32) {
    let angle = (part - 0.5) * core::f32::consts::FRAC_PI_2;
    // The sine and the cosine, which `core` does not have. The angle is under 52 degrees, and there these are right to
    // more digits than the number has.
    let square = angle * angle;
    let sine = angle * (1.0 - square / 6.0 * (1.0 - square / 20.0 * (1.0 - square / 42.0 * (1.0 - square / 72.0))));
    let cosine = 1.0 - square / 2.0 * (1.0 - square / 12.0 * (1.0 - square / 30.0 * (1.0 - square / 56.0)));
    (PACE * sine, -PACE * cosine)
}

#[cfg(test)]
impl Game {
    pub const fn wall(&self) -> u64 {
        self.wall
    }
}
