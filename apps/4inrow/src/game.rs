// SPDX-License-Identifier: GPL-3.0-only

//! The rules, with no time and no display in them.

pub const COLUMNS: usize = 7;
pub const ROWS: usize = 6;
const PLACES: usize = COLUMNS * ROWS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Player {
    X,
    O,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Won(Player),
    Draw,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    pub column: usize,
    /// From the bottom.
    pub row: usize,
}

/// It only grows by [`Game::drop`], so there is none that nobody could have played.
pub struct Game {
    places: [[Option<Player>; ROWS]; COLUMNS],
    /// The column of each piece, in the order in which they fell.
    drops: [u8; PLACES],
    count: usize,
}

impl Game {
    pub const fn new() -> Self {
        Self { places: [[None; ROWS]; COLUMNS], drops: [0; PLACES], count: 0 }
    }

    pub fn drops(&self) -> &[u8] {
        &self.drops[..self.count]
    }

    /// X begins every game.
    pub const fn turn(&self) -> Player {
        if self.count.is_multiple_of(2) { Player::X } else { Player::O }
    }

    pub fn at(&self, Place { column, row }: Place) -> Option<Player> {
        *self.places.get(column)?.get(row)?
    }

    /// Where a piece in this column comes to rest. None is that the column is full.
    pub fn landing(&self, column: usize) -> Option<Place> {
        let row = self.places.get(column)?.iter().position(Option::is_none)?;
        Some(Place { column, row })
    }

    /// Says whether a piece fell. None does in a full column, or after the end.
    pub fn drop(&mut self, column: usize) -> bool {
        let Some(place) = self.landing(column).filter(|_| self.end().is_none()) else { return false };
        self.places[column][place.row] = Some(self.turn());
        self.drops[self.count] = column as u8;
        self.count += 1;
        true
    }

    /// Whether the piece here is one of four or more in a line.
    pub fn is_in_line(&self, place: Place) -> bool {
        let Some(player) = self.at(place) else { return false };
        let beside = |across: isize, up: isize| {
            let next = |at: &Place| {
                let (column, row) = (at.column.checked_add_signed(across)?, at.row.checked_add_signed(up)?);
                Some(Place { column, row }).filter(|next| self.at(*next) == Some(player))
            };
            core::iter::successors(next(&place), next).count()
        };
        let ways = [(1, 0), (0, 1), (1, 1), (1, -1)];
        ways.into_iter().any(|(across, up)| beside(across, up) + 1 + beside(-across, -up) >= 4)
    }

    pub fn end(&self) -> Option<End> {
        let column = usize::from(*self.drops().last()?);
        let row = self.places[column].iter().rposition(Option::is_some)?;
        let last = Place { column, row };
        match self.at(last) {
            Some(player) if self.is_in_line(last) => Some(End::Won(player)),
            _ => (self.count == PLACES).then_some(End::Draw),
        }
    }
}

#[cfg(test)]
mod tests;
