// SPDX-License-Identifier: GPL-3.0-only

//! The rules, with no time and no display in them.

/// Eight columns of eight squares. The number of a square is its column times eight, and then its row, which is also its
/// place in the file of Momentum's game.
pub const SIDE: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    White,
    Black,
}

/// A bit for each square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    pub white: u64,
    pub black: u64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub board: Board,
    /// The color of the person. The Flipper has the other one.
    pub person: Color,
    /// Who takes the next square. When the game is over it says nothing.
    pub turn: Color,
    pub cursor: u8,
}

/// Where the squares go when they all move by one, in each of the eight ways: this much up in the number and then this
/// much down, without those that came in again on the other side.
const WAYS: [(u32, u32, u64); 8] = {
    const NOT_FIRST_ROW: u64 = 0xfefe_fefe_fefe_fefe;
    const NOT_LAST_ROW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    [
        (1, 0, NOT_FIRST_ROW),
        (0, 1, NOT_LAST_ROW),
        (8, 0, u64::MAX),
        (0, 8, u64::MAX),
        (9, 0, NOT_FIRST_ROW),
        (0, 9, NOT_LAST_ROW),
        (7, 0, NOT_LAST_ROW),
        (0, 7, NOT_FIRST_ROW),
    ]
};

const fn moved(squares: u64, (up, down, stays): (u32, u32, u64)) -> u64 {
    squares << up >> down & stays
}

impl Color {
    pub const fn other(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }
}

impl Board {
    const START: Self = Self { white: 1 << 27 | 1 << 36, black: 1 << 28 | 1 << 35 };

    pub const fn of(self, color: Color) -> u64 {
        match color {
            Color::White => self.white,
            Color::Black => self.black,
        }
    }

    pub const fn empty(self) -> u64 {
        !(self.white | self.black)
    }

    /// The squares that this color may take: those from where a line of the other color goes to one of its own.
    pub fn allowed(self, color: Color) -> u64 {
        let (own, others) = (self.of(color), self.of(color.other()));
        let reached = WAYS.into_iter().fold(0, |allowed, way| {
            let mut line = moved(own, way) & others;
            // A line is never longer than six.
            for _ in 1..6 {
                line |= moved(line, way) & others;
            }
            allowed | moved(line, way)
        });
        reached & self.empty()
    }

    /// The board once this color has this square, which it may take.
    pub fn with(self, square: u8, color: Color) -> Self {
        let (own, others) = (self.of(color), self.of(color.other()));
        let taken = WAYS.into_iter().fold(1 << square, |taken, way| {
            let mut line = moved(1 << square, way) & others;
            for _ in 1..6 {
                line |= moved(line, way) & others;
            }
            if moved(line, way) & own == 0 { taken } else { taken | line }
        });
        match color {
            Color::White => Self { white: own | taken, black: others & !taken },
            Color::Black => Self { white: others & !taken, black: own | taken },
        }
    }

    /// Nobody may take any more.
    pub fn is_over(self) -> bool {
        self.allowed(Color::White) == 0 && self.allowed(Color::Black) == 0
    }

    pub const fn count(self, color: Color) -> u32 {
        self.of(color).count_ones()
    }
}

impl Game {
    /// The person has the white ones and begins, as in Momentum.
    pub const fn new() -> Self {
        Self { board: Board::START, person: Color::White, turn: Color::White, cursor: 29 }
    }

    pub fn is_persons_turn(&self) -> bool {
        self.turn == self.person
    }

    /// Whether the square is one that the person may take now.
    pub fn is_allowed(&self, square: u8) -> bool {
        self.is_persons_turn() && self.board.allowed(self.person) >> square & 1 == 1
    }

    /// Whoever has the turn takes this square, which the rules allow. Says whether the other one can do nothing with
    /// the turn, and it stays where it was.
    pub fn take(&mut self, square: u8) -> bool {
        self.board = self.board.with(square, self.turn);
        let is_passed = self.board.allowed(self.turn.other()) == 0 && !self.board.is_over();
        if !is_passed {
            self.turn = self.turn.other();
        }
        is_passed
    }

    /// What is left of a file that says that who cannot move has the turn, as those of Momentum may.
    pub fn settle(&mut self) {
        if self.board.allowed(self.turn) == 0 {
            self.turn = self.turn.other();
        }
    }
}

#[cfg(test)]
mod tests;
