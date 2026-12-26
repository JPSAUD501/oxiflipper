// SPDX-License-Identifier: GPL-3.0-only

//! Goes through a field as a person who never guesses, with two rules: a number that has all its mines opens the rest
//! around it, and one with as many covered tiles as mines marks them all.

use oxiflipper_kit::Random;

use crate::{
    field::{Field, any},
    tiles::{At, Tiles},
};

/// How many mines may be moved before other ones are laid.
const MOVES: u16 = 400;

pub struct Solver {
    first: At,
    /// What the person knows.
    open: Tiles,
    mines: Tiles,
    moves: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Got {
    Further,
    /// Every tile without a mine is open.
    Through,
    Stuck,
}

impl Solver {
    pub fn new(first: At) -> Self {
        Self { first, open: Tiles::one(first), mines: Tiles::NONE, moves: 0 }
    }

    /// Goes over the field once.
    pub fn go(&mut self, field: &Field) -> Got {
        let all = field.plan.size.all();
        if (self.open | field.mines) == all {
            return Got::Through;
        }
        let mut got = Got::Stuck;
        let mut unknown = all & !self.open & !self.mines;
        for at in (self.open & unknown.spread()).each() {
            let (known, covered, number) = (self.mines.around(at), unknown.around(at), field.number(at));
            let rest = if known == number {
                &mut self.open
            } else if known + covered == number {
                &mut self.mines
            } else {
                continue;
            };
            // What is around it may have been found since this pass began.
            if covered > 0 {
                let new = unknown & Tiles::one(at).spread();
                (*rest, unknown, got) = (*rest | new, unknown & !new, Got::Further);
            }
        }
        got
    }

    /// One more time over the field. When it is stuck, a mine at the edge of what is known goes to where nothing is
    /// known yet. What was found before stays true: a number that told something has no covered tile left beside it, so
    /// it does not change. True is that nobody has to guess in this field.
    pub fn improve(&mut self, field: &mut Field, random: &mut Random) -> bool {
        match self.go(field) {
            Got::Through => return true,
            Got::Further => return false,
            Got::Stuck => {}
        }
        let unknown = field.plan.size.all() & !self.open & !self.mines;
        let edge = self.open.spread();
        let safe = unknown & !field.mines & !field.plan.size.corners();
        let place = any(safe & !edge, random).or_else(|| any(safe, random));
        match (any(unknown & field.mines & edge, random), place) {
            (Some(mine), Some(place)) if self.moves < MOVES => {
                field.mines.flip(mine);
                field.mines.flip(place);
                self.moves += 1;
            }
            _ => {
                field.lay(self.first, random);
                *self = Self::new(self.first);
            }
        }
        false
    }

    /// Momentum's app takes a field when every mine is known.
    #[cfg(test)]
    pub fn knows_all_mines(&self, field: &Field) -> bool {
        self.mines == field.mines
    }
}
