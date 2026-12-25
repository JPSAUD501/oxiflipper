// SPDX-License-Identifier: GPL-3.0-only

//! The rules of Gecko. The way that it ran is in sixteenths of a dot.

#[cfg(test)]
mod tests;

use oxiflipper_arcade::{ACROSS, ALONG};
use oxiflipper_kit::Random;

/// Where the gecko is along the walls, and its size.
pub const PLACE: i32 = 12;
pub const LENGTH: i32 = 11;
pub const BREADTH: i32 = 7;
/// How far a thorn comes out of its wall.
pub const THORN: i32 = 9;

const DOT: i32 = 16;
/// From one wall to the other.
const WAY: i32 = ACROSS - BREADTH;
/// Dots of a leap in each step.
const LEAP: i32 = 7;
/// Steps that a leap takes, and a little more for the person.
const TIME: i32 = 13;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wall {
    Near,
    Far,
}

impl Wall {
    const fn other(self) -> Self {
        match self {
            Self::Near => Self::Far,
            Self::Far => Self::Near,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Thorns {
    /// In sixteenths.
    along: i32,
    pub length: i32,
    pub wall: Wall,
}

impl Thorns {
    pub const fn along(&self) -> i32 {
        self.along.div_euclid(DOT)
    }

    /// Where they are from one wall to the other.
    pub const fn across(&self) -> i32 {
        match self.wall {
            Wall::Near => 0,
            Wall::Far => ACROSS - THORN,
        }
    }
}

#[derive(Clone)]
pub struct Gecko {
    pub thorns: [Thorns; 4],
    pub across: i32,
    /// The wall that it is on, or on its way to.
    pub wall: Wall,
    ran: u32,
}

impl Gecko {
    pub fn new(random: &mut Random) -> Self {
        let first = Thorns { along: ALONG * DOT, length: 8, wall: Wall::Near };
        let mut game = Self { thorns: [first; 4], across: 0, wall: Wall::Near, ran: 0 };
        for at in 1..game.thorns.len() {
            game.thorns[at] = game.next(game.thorns[at - 1], random);
        }
        game
    }

    /// One point for the length of the gecko.
    pub fn score(&self) -> u16 {
        u16::try_from(self.ran / (LENGTH * DOT) as u32).unwrap_or(u16::MAX)
    }

    pub fn is_leaping(&self) -> bool {
        self.across != self.goal()
    }

    const fn goal(&self) -> i32 {
        match self.wall {
            Wall::Near => 0,
            Wall::Far => WAY,
        }
    }

    fn pace(&self) -> i32 {
        32 + i32::from(self.score().min(320)) / 8
    }

    /// There is always the time to leap between two of them, however fast it goes.
    fn next(&self, before: Thorns, random: &mut Random) -> Thorns {
        let room = self.pace() * TIME + (LENGTH + random.below(34) as i32) * DOT;
        let wall = if random.below(3) == 0 { before.wall } else { before.wall.other() };
        Thorns { along: before.along + before.length * DOT + room, length: 8 + 4 * random.below(3) as i32, wall }
    }

    /// It cannot turn back in the air.
    pub fn leap(&mut self) {
        if !self.is_leaping() {
            self.wall = self.wall.other();
        }
    }

    /// Whether the game goes on.
    pub fn step(&mut self, random: &mut Random) -> bool {
        let pace = self.pace();
        self.ran = self.ran.saturating_add(pace as u32);
        self.across += (self.goal() - self.across).clamp(-LEAP, LEAP);
        for thorns in &mut self.thorns {
            thorns.along -= pace;
        }
        if self.thorns[0].along() + self.thorns[0].length < 0 {
            self.thorns.rotate_left(1);
            let last = self.thorns.len() - 1;
            self.thorns[last] = self.next(self.thorns[last - 1], random);
        }
        // A dot less on each side: a tip that only touches does not count.
        !self.thorns.iter().any(|thorns| {
            let (along, across) = (thorns.along(), thorns.across());
            along + 1 < PLACE + LENGTH
                && along + thorns.length - 1 > PLACE
                && across + 1 < self.across + BREADTH
                && across + THORN - 1 > self.across
        })
    }
}
