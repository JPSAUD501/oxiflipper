// SPDX-License-Identifier: GPL-3.0-only

//! The rules, with no time and no display in them. The pieces, how they turn, what they do when they do not fit after
//! that, and how much faster they fall are those of Momentum's game.

use oxiflipper_kit::Random;

pub const COLUMNS: i8 = 10;
pub const ROWS: i8 = 20;

type Cell = (i8, i8);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Z,
    S,
    L,
    J,
    T,
    I,
    O,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece {
    shape: Shape,
    /// The first one stays where it is when the piece turns.
    pub cells: [Cell; 4],
    /// How many quarters it was turned, from 0 to 3.
    turns: usize,
}

pub struct Game {
    /// From the top, with a bit for each column that has something.
    rows: [u16; ROWS as usize],
    pub piece: Piece,
    pub next: Shape,
    /// Each shape comes once before any comes again.
    bag: [Shape; 7],
    /// How many of them are still in it.
    left: usize,
    pub lines: u16,
    /// Milliseconds for each row that it falls.
    pub pace: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fell {
    Further,
    /// It is a part of the field now, and the next one came.
    Landed,
    /// There is no place for the next one.
    Over,
}

const SLOWEST: u32 = 500;
const FASTEST: u32 = 100;

impl Shape {
    pub const ALL: [Self; 7] = [Self::Z, Self::S, Self::L, Self::J, Self::T, Self::I, Self::O];

    /// Where it comes into the field.
    pub const fn cells(self) -> [Cell; 4] {
        match self {
            Self::Z => [(5, 1), (4, 0), (5, 0), (6, 1)],
            Self::S => [(5, 1), (4, 1), (5, 0), (6, 0)],
            Self::L => [(5, 1), (4, 1), (6, 1), (6, 0)],
            Self::J => [(5, 1), (4, 0), (4, 1), (6, 1)],
            Self::T => [(5, 1), (4, 1), (5, 0), (6, 1)],
            Self::I => [(5, 1), (4, 1), (6, 1), (7, 1)],
            Self::O => [(5, 1), (5, 0), (6, 0), (6, 1)],
        }
    }

    /// How far to move it once it is turned, after this many turns. The first of them that fits is taken.
    const fn moves(self, turns: usize) -> [Cell; 5] {
        const MOST: [[Cell; 5]; 4] = [
            [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
            [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
            [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
            [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
        ];
        const I: [[Cell; 5]; 4] = [
            [(1, 0), (-1, 0), (2, 0), (-1, 1), (2, -2)],
            [(0, 1), (-1, 1), (2, 1), (-1, -1), (2, 2)],
            [(-1, 0), (1, 0), (-2, 0), (1, -1), (-2, 2)],
            [(0, -1), (1, -1), (-2, -1), (1, 1), (-2, -2)],
        ];
        // It only has to stay where it is.
        const O: [[Cell; 5]; 4] = [[(0, -1); 5], [(1, 0); 5], [(0, 1); 5], [(-1, 0); 5]];
        match self {
            Self::I => I[turns],
            Self::O => O[turns],
            _ => MOST[turns],
        }
    }
}

impl Piece {
    const fn new(shape: Shape) -> Self {
        Self { shape, cells: shape.cells(), turns: 0 }
    }

    fn moved(self, across: i8, down: i8) -> Self {
        Self { cells: self.cells.map(|(x, y)| (x + across, y + down)), ..self }
    }

    fn turned(self) -> Self {
        let (middle, about) = self.cells[0];
        let cells = self.cells.map(|(x, y)| (middle - (y - about), about + (x - middle)));
        Self { cells, turns: (self.turns + 1) % 4, ..self }
    }
}

impl Game {
    pub fn new(random: &mut Random) -> Self {
        let mut game = Self {
            rows: [0; ROWS as usize],
            piece: Piece::new(Shape::Z),
            next: Shape::Z,
            bag: Shape::ALL,
            left: 0,
            lines: 0,
            pace: SLOWEST,
        };
        game.next = game.draw(random);
        game.piece = Piece::new(game.next);
        game.next = game.draw(random);
        game
    }

    fn draw(&mut self, random: &mut Random) -> Shape {
        if self.left == 0 {
            random.shuffle(&mut self.bag);
            self.left = self.bag.len();
        }
        self.left -= 1;
        self.bag[self.left]
    }

    /// Whether something lies there. What moves is not a part of it.
    pub fn is_taken(&self, (x, y): Cell) -> bool {
        self.rows.get(y as usize).is_some_and(|row| row >> x & 1 == 1)
    }

    fn fits(&self, piece: &Piece) -> bool {
        let is_free =
            |cell: &Cell| (0..COLUMNS).contains(&cell.0) && (0..ROWS).contains(&cell.1) && !self.is_taken(*cell);
        piece.cells.iter().all(is_free)
    }

    /// Moves it by this many columns, when it fits there.
    pub fn slide(&mut self, across: i8) -> bool {
        let moved = self.piece.moved(across, 0);
        let fits = self.fits(&moved);
        if fits {
            self.piece = moved;
        }
        fits
    }

    /// Clockwise, when there is a place for it.
    pub fn turn(&mut self) -> bool {
        let turned = self.piece.turned();
        let moves = self.piece.shape.moves(self.piece.turns);
        let found = moves.into_iter().map(|(x, y)| turned.moved(x, y)).find(|piece| self.fits(piece));
        self.piece = found.unwrap_or(self.piece);
        found.is_some()
    }

    /// One row down.
    pub fn fall(&mut self, random: &mut Random) -> Fell {
        let moved = self.piece.moved(0, 1);
        if self.fits(&moved) {
            self.piece = moved;
            return Fell::Further;
        }
        for (x, y) in self.piece.cells {
            self.rows[y as usize] |= 1 << x;
        }
        self.clear();
        let next = Piece::new(self.next);
        if !self.fits(&next) {
            return Fell::Over;
        }
        self.piece = next;
        self.next = self.draw(random);
        Fell::Landed
    }

    /// Takes the full rows away.
    fn clear(&mut self) {
        const FULL: u16 = (1 << COLUMNS) - 1;
        let before = self.lines / 10;
        for at in 0..self.rows.len() {
            if self.rows[at] == FULL {
                self.rows.copy_within(..at, 1);
                self.rows[0] = 0;
                self.lines = self.lines.saturating_add(1);
            }
        }
        // Each ten make it faster, by less each time.
        let tens = self.lines / 10;
        if tens != before {
            let pace = self.pace - 100 / u32::from(tens);
            self.pace = if pace >= FASTEST { pace } else { self.pace };
        }
    }
}

#[cfg(test)]
mod tests;
