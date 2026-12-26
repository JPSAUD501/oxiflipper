// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Random;

use crate::tiles::{At, Size, Tiles};

/// How many of a hundred tiles have a mine.
const MINES: [u32; 3] = [15, 17, 19];

/// What a field is made from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan {
    pub size: Size,
    /// Easy, medium and hard, from 0 to 2.
    pub difficulty: u8,
}

impl Plan {
    pub fn mines(self) -> u32 {
        self.size.tiles() * MINES[usize::from(self.difficulty.min(2))] / 100
    }
}

/// The mines, and what the person did with the field.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Field {
    pub plan: Plan,
    /// None are there before the first tile is open.
    pub mines: Tiles,
    pub open: Tiles,
    pub flags: Tiles,
}

/// What came of an open tile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Came {
    Nothing,
    Open,
    Won,
    Lost,
}

impl Field {
    pub const fn new(plan: Plan) -> Self {
        Self { plan, mines: Tiles::NONE, open: Tiles::NONE, flags: Tiles::NONE }
    }

    pub fn has_begun(&self) -> bool {
        !self.open.is_empty()
    }

    pub const fn is_covered(&self, at: At) -> bool {
        !self.open.has(at)
    }

    /// How many mines there are around this tile.
    pub fn number(&self, at: At) -> u32 {
        self.mines.around(at)
    }

    pub fn is_lost(&self) -> bool {
        !(self.open & self.mines).is_empty()
    }

    pub fn is_won(&self) -> bool {
        self.has_begun() && (self.open | self.mines) == self.plan.size.all() && !self.is_lost()
    }

    pub fn is_over(&self) -> bool {
        self.is_lost() || self.is_won()
    }

    pub fn flags_left(&self) -> u32 {
        self.plan.mines().saturating_sub(self.flags.count())
    }

    /// Puts the mines anywhere but around the first tile and in the corners, where a number says the least.
    pub fn lay(&mut self, first: At, random: &mut Random) {
        let mut free = self.plan.size.all() & !self.plan.size.corners() & !Tiles::one(first).spread();
        self.mines = Tiles::NONE;
        for _ in 0..self.plan.mines() {
            let Some(at) = any(free, random) else { break };
            self.mines.flip(at);
            free.flip(at);
        }
    }

    pub fn open(&mut self, at: At) -> Came {
        if self.open.has(at) || self.flags.has(at) {
            return Came::Nothing;
        }
        self.clear(at);
        self.came()
    }

    /// Opens what is around an open number that has all its flags. A flag at the wrong place loses the game.
    pub fn open_around(&mut self, at: At) -> Came {
        let covered = Tiles::one(at).spread() & self.plan.size.all() & !self.open & !self.flags;
        if self.is_covered(at) || covered.is_empty() || self.flags.around(at) < self.number(at) {
            return Came::Nothing;
        }
        for at in covered.each() {
            self.clear(at);
        }
        self.came()
    }

    /// Puts a flag on a covered tile or takes it away. False is that all of them are in use, or that the tile is open.
    pub fn flag(&mut self, at: At) -> bool {
        let can = self.is_covered(at) && (self.flags.has(at) || self.flags_left() > 0);
        if can {
            self.flags.flip(at);
        }
        can
    }

    /// The closest other tile that is covered and has no flag.
    pub fn closest(&self, from: At) -> Option<At> {
        let far = |at: &At| {
            let (x, y) = (at.x.abs_diff(from.x), at.y.abs_diff(from.y));
            (x.max(y), x.min(y))
        };
        let covered = self.plan.size.all() & !self.open & !self.flags;
        covered.each().filter(|at| *at != from).min_by_key(far)
    }

    /// Opens a tile, and all around each one that has no mine beside it.
    fn clear(&mut self, at: At) {
        let zeros = !self.mines.spread();
        let mut new = Tiles::one(at) & !self.open;
        while !new.is_empty() {
            self.open = self.open | new;
            new = (new & zeros).spread() & self.plan.size.all() & !self.open & !self.flags;
        }
    }

    fn came(&mut self) -> Came {
        if self.is_lost() {
            Came::Lost
        } else if self.is_won() {
            // Whatever is still covered is a mine.
            self.flags = self.mines;
            Came::Won
        } else {
            Came::Open
        }
    }
}

pub fn any(tiles: Tiles, random: &mut Random) -> Option<At> {
    tiles.each().nth(random.below(tiles.count()) as usize)
}
