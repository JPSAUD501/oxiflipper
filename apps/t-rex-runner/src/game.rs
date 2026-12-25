// SPDX-License-Identifier: GPL-3.0-only

//! The rules, which are those of Momentum's game: how high and how long the dinosaur jumps, when a cactus comes, and
//! how much faster it goes after each one. A step is 50 ms.

#[cfg(test)]
mod tests;

use oxiflipper_arcade::Went;

/// Where the dinosaur is, from the left, and its size.
pub const PLACE: i32 = 10;
pub const LENGTH: i32 = 20;
pub const TALL: i32 = 22;
/// How long and how high a cactus is.
pub const CACTUS: i32 = 10;

/// Heights are in twentieths of a dot, so a speed in dots per second is what a step adds.
const DOT: i32 = 20;
const JUMP: i32 = 30;
/// It is pulled down more and more: by this much more in each step, in dots per second and second.
const PULL: i32 = 3;
/// Under this it touches a cactus that is there.
const CLEAR: i32 = 2 * DOT;
/// Where a cactus comes from.
const FAR: i32 = 120;

#[derive(Default)]
pub struct Run {
    height: i32,
    /// In dots per second. Up is more than zero.
    speed: i32,
    pull: i32,
    /// From the left, when there is one.
    pub cactus: Option<i32>,
    /// How many were passed.
    pub passed: u32,
    /// How far it ran, in dots, for the ground.
    pub ran: u32,
    pub steps: u32,
}

impl Run {
    /// How high its feet are, in whole dots.
    pub const fn height(&self) -> i32 {
        self.height / DOT
    }

    pub const fn is_in_the_air(&self) -> bool {
        self.height > 0
    }

    pub const fn jump(&mut self) {
        if !self.is_in_the_air() {
            self.speed = JUMP;
        }
    }

    /// Dots in a step. It begins with one, and each cactus adds 3 dots per second. A part of a dot counts as a whole.
    const fn pace(&self) -> u32 {
        (20 + 3 * self.passed).div_ceil(20)
    }

    /// `chance` gives one of the numbers from 0 to one less than this.
    pub fn step(&mut self, mut chance: impl FnMut(u32) -> u32) -> Went {
        self.steps = self.steps.wrapping_add(1);
        self.pull += PULL;
        self.speed -= self.pull / DOT;
        self.height += self.speed;
        if self.height <= 0 {
            (self.height, self.speed, self.pull) = (0, 0, 0);
        }
        let pace = self.pace();
        self.ran = self.ran.wrapping_add(pace);
        self.cactus = match self.cactus.map(|cactus| cactus - pace as i32) {
            Some(gone) if gone <= 0 => {
                self.passed += 1;
                None
            }
            None => chance(256).is_multiple_of(30).then_some(FAR),
            there => there,
        };
        let is_hit = self.height <= CLEAR && self.cactus.is_some_and(|cactus| cactus <= PLACE + LENGTH);
        if is_hit { Went::Over } else { Went::On }
    }
}
