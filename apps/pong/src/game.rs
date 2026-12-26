// SPDX-License-Identifier: GPL-3.0-only

//! The rules, as in Momentum. Places are those of landscape, where the person is on the right. Each is the corner at the
//! top left.

use core::cmp::Ordering;

pub const WIDE: i32 = 128;
pub const HIGH: i32 = 64;
/// Milliseconds from one step to the next.
pub const PACE: u32 = 50;
pub const BALL: i32 = 4;
/// How thick a paddle is, and how long.
pub const PADDLE: (i32, i32) = (3, 8);
pub const PERSON: i32 = 124;
pub const RIVAL: i32 = 1;

/// The rival looks at the ball from here on.
const SIGHT: i32 = 42;
const RIVAL_PACE: i32 = 2;
/// The last place of a paddle and of the ball. The first one is 1.
const LAST_PADDLE: i32 = HIGH - 1 - PADDLE.1;
const LAST_ACROSS: i32 = WIDE - 1 - BALL;
const LAST_DOWN: i32 = HIGH - 1 - BALL;
/// The dots at a press, and then in each step while the key is held, once it was down for more than this many.
const TAP: i32 = 4;
const STRIDE: i32 = 3;
const HELD: u8 = 2;
/// The steps that the ball waits in the middle, so that nobody misses it.
const WAIT: u8 = 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Person,
    Rival,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ball {
    pub x: i32,
    pub y: i32,
    pub towards: Side,
    pub is_down: bool,
    /// The dots of a step, across and down.
    pub pace: (i32, i32),
}

pub struct Game {
    pub ball: Ball,
    pub person: i32,
    pub rival: i32,
    /// Of the person, and of the rival.
    pub points: (u16, u16),
    held: Option<(i32, u8)>,
    /// How many keys are down for each way. The last one counts, and the other way goes on once that one is up.
    down: [u8; 2],
    wait: u8,
}

impl Ball {
    pub const fn new(towards: Side, is_down: bool) -> Self {
        Self { x: 62, y: 30, towards, is_down, pace: (1, 1) }
    }

    fn is_at(&self, paddle: i32) -> bool {
        (paddle - BALL..=paddle + PADDLE.1).contains(&self.y)
    }
}

impl Game {
    pub const fn new(ball: Ball) -> Self {
        Self { ball, person: 28, rival: 28, points: (0, 0), held: None, down: [0; 2], wait: WAIT }
    }

    /// At once, and then on for as long as the key is down.
    pub fn go(&mut self, way: i32) {
        self.down[side(way)] += 1;
        self.held = Some((way, 0));
        self.shift(TAP * way);
    }

    pub fn stop(&mut self, way: i32) {
        self.down[side(way)] = self.down[side(way)].saturating_sub(1);
        if self.down[side(way)] == 0 && self.held.is_some_and(|(held, _)| held == way) {
            self.held = (self.down[side(-way)] > 0).then_some((-way, HELD));
        }
    }

    /// No key is down any more, and the person has the time to find the ball.
    pub const fn get_ready(&mut self) {
        (self.held, self.down, self.wait) = (None, [0; 2], WAIT);
    }

    fn shift(&mut self, by: i32) {
        self.person = (self.person + by).clamp(1, LAST_PADDLE);
    }

    /// Who has more points, if anybody has.
    pub fn leader(&self) -> Option<Side> {
        match self.points.0.cmp(&self.points.1) {
            Ordering::Greater => Some(Side::Person),
            Ordering::Less => Some(Side::Rival),
            Ordering::Equal => None,
        }
    }

    /// `chance` gives a new pace, from 1 to 3. Says whether somebody got a point.
    pub fn step(&mut self, chance: impl FnMut() -> i32) -> bool {
        if let Some((way, steps)) = &mut self.held {
            *steps = steps.saturating_add(1);
            if *steps > HELD {
                let by = STRIDE * *way;
                self.shift(by);
            }
        }
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        let is_point = self.advance(chance);
        if is_point {
            self.wait = WAIT;
        }
        is_point
    }

    fn advance(&mut self, mut chance: impl FnMut() -> i32) -> bool {
        let mut pace = || (chance(), chance());
        let ball = &mut self.ball;
        if ball.towards == Side::Rival && ball.x <= SIGHT {
            let far = (ball.y + BALL / 2) - (self.rival + PADDLE.1 / 2);
            self.rival = (self.rival + RIVAL_PACE * far.signum()).clamp(1, LAST_PADDLE);
        }

        let mut is_point = false;
        if ball.x >= PERSON - BALL && ball.is_at(self.person) {
            ball.towards = Side::Rival;
            ball.x -= ball.pace.0;
            ball.pace = pace();
        } else if ball.x <= RIVAL + PADDLE.0 && ball.is_at(self.rival) {
            ball.towards = Side::Person;
            ball.x += ball.pace.0;
            ball.pace = pace();
        } else {
            let x = match ball.towards {
                Side::Person => ball.x + ball.pace.0,
                Side::Rival => ball.x - ball.pace.0,
            };
            if (1..=LAST_ACROSS).contains(&x) {
                ball.x = x;
            } else {
                // It goes to the one who got the point.
                let (winner, points) = match ball.towards {
                    Side::Person => (Side::Rival, &mut self.points.1),
                    Side::Rival => (Side::Person, &mut self.points.0),
                };
                *points = points.saturating_add(1);
                *ball = Ball::new(winner, ball.is_down);
                is_point = true;
            }
        }

        let y = if ball.is_down { ball.y + ball.pace.1 } else { ball.y - ball.pace.1 };
        ball.y = y.clamp(1, LAST_DOWN);
        if ball.y != y {
            (ball.is_down, ball.pace) = (!ball.is_down, pace());
        }
        is_point
    }
}

fn side(way: i32) -> usize {
    usize::from(way > 0)
}

#[cfg(test)]
mod tests;
