// SPDX-License-Identifier: GPL-3.0-only

//! The rules, in the order of Momentum's, so that the same random numbers give the same game.

use oxiflipper_design::Key;
use oxiflipper_kit::Random;

#[cfg(test)]
mod tests;

/// The sides of a cell where its root goes on to the next one. None of them is a cell without a root.
pub type Cell = u8;
pub const UP: Cell = 0b1000;
pub const DOWN: Cell = 0b0100;
pub const LEFT: Cell = 0b0010;
pub const RIGHT: Cell = 0b0001;

/// The most cells that a piece is wide or high.
pub const LARGEST: usize = 7;
/// How much water there can be.
pub const MOST_WATER: usize = 4;
const SWAPS: u8 = 5;
/// The cells that a root begins with.
const START: usize = 5;

/// How many cells a field is wide and high.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Wide,
    Tall,
}

impl Field {
    pub const MOST_COLUMNS: usize = 42;
    pub const MOST_ROWS: usize = 35;

    /// The wide one is Momentum's. The other one has about as many cells.
    pub const fn size(self) -> (u8, u8) {
        match self {
            Self::Wide => (42, 18),
            Self::Tall => (21, 35),
        }
    }
}

pub struct Piece {
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
    /// From its upper left corner, by rows.
    pub cells: [[Cell; LARGEST]; LARGEST],
}

impl Piece {
    /// Two roots from one place, a few steps long, with more ends here and there.
    fn new(x: u8, y: u8, random: &mut Random) -> Self {
        const MIDDLE: usize = LARGEST / 2;
        let mut cells = [[0; LARGEST]; LARGEST];
        for _ in 0..2 {
            let mut at = (MIDDLE, MIDDLE);
            let mut way = any_way(random);
            for _ in 0..4 {
                if random.below(100) >= 70 {
                    way = any_way(random);
                }
                let Some(next) = next_to(at, way, (LARGEST, LARGEST)) else { continue };
                cells[at.1][at.0] |= way;
                cells[next.1][next.0] |= opposite(way);
                at = next;
            }
        }
        for cell in cells.iter_mut().flatten().filter(|cell| **cell != 0) {
            for _ in 0..4 {
                if random.below(100) < 50 {
                    *cell |= any_way(random);
                }
            }
        }
        // Without the empty rows and columns around it.
        let taken = || (0..LARGEST).flat_map(|y| (0..LARGEST).map(move |x| (x, y))).filter(|(x, y)| cells[*y][*x] != 0);
        let (left, right) = taken().fold((MIDDLE, MIDDLE), |(low, high), (x, _)| (low.min(x), high.max(x)));
        let (top, bottom) = taken().fold((MIDDLE, MIDDLE), |(low, high), (_, y)| (low.min(y), high.max(y)));
        let mut piece = Self {
            x,
            y,
            width: (right - left + 1) as u8,
            height: (bottom - top + 1) as u8,
            cells: [[0; LARGEST]; LARGEST],
        };
        for (x, y) in taken() {
            piece.cells[y - top][x - left] = cells[y][x];
        }
        piece
    }

    /// Where each of its cells is in the field, and what is in it.
    pub fn cells(&self) -> impl Iterator<Item = ((u8, u8), Cell)> {
        let all = (0..self.height).flat_map(|y| (0..self.width).map(move |x| (x, y)));
        all.map(|(x, y)| ((self.x + x, self.y + y), self.cells[usize::from(y)][usize::from(x)]))
            .filter(|(_, cell)| *cell != 0)
    }

    /// Into the field, when it would be partly outside.
    fn fit(&mut self, field: Field) {
        let (columns, rows) = field.size();
        self.x = self.x.min(columns - self.width);
        self.y = self.y.min(rows - self.height);
    }
}

fn any_way(random: &mut Random) -> Cell {
    1 << random.below(4)
}

const fn opposite(way: Cell) -> Cell {
    match way {
        UP => DOWN,
        DOWN => UP,
        LEFT => RIGHT,
        _ => LEFT,
    }
}

fn next_to((x, y): (usize, usize), way: Cell, (columns, rows): (usize, usize)) -> Option<(usize, usize)> {
    let (x, y) = match way {
        UP => (x, y.checked_sub(1)?),
        DOWN => (x, y + 1),
        LEFT => (x.checked_sub(1)?, y),
        _ => (x + 1, y),
    };
    (x < columns && y < rows).then_some((x, y))
}

/// What came of a press of OK.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Done {
    Grown {
        /// It got to water.
        has_drunk: bool,
    },
    Swapped,
    /// It did not fit, and there was nothing left to swap it with.
    Over,
}

/// What OK does with the piece where it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fits {
    Place,
    Swap,
    End,
}

pub struct Game {
    pub field: Field,
    /// By rows.
    pub cells: [[Cell; Field::MOST_COLUMNS]; Field::MOST_ROWS],
    pub water: [Option<(u8, u8)>; MOST_WATER],
    /// How much of it the root got to.
    pub drunk: u8,
    pub swaps: u8,
    pub piece: Piece,
}

impl Game {
    pub fn new(field: Field, random: &mut Random) -> Self {
        let (columns, rows) = field.size();
        let middle = columns / 2;
        let piece = Piece::new(middle, 4, random);
        let mut game = Self {
            field,
            cells: [[0; Field::MOST_COLUMNS]; Field::MOST_ROWS],
            water: [None; MOST_WATER],
            drunk: 0,
            swaps: SWAPS,
            piece,
        };
        game.piece.fit(field);
        let start: [(u8, u8, Cell); START] = [
            (middle, 0, UP | DOWN),
            (middle, 1, UP | DOWN | LEFT | RIGHT),
            (middle - 1, 1, RIGHT | DOWN),
            (middle + 1, 1, LEFT | DOWN),
            (middle, 2, UP),
        ];
        for (x, y, cell) in start {
            game.cells[usize::from(y)][usize::from(x)] = cell;
        }
        for at in 0..=random.below(MOST_WATER as u32) as usize {
            let place = (random.below(columns.into()) as u8, random.below(rows.into()) as u8);
            // Two in the same place are one.
            if !game.water.contains(&Some(place)) {
                game.water[at] = Some(place);
            }
        }
        game
    }

    pub fn cell(&self, x: u8, y: u8) -> Cell {
        self.cells[usize::from(y)][usize::from(x)]
    }

    /// Ten for each cell with a root, and as much as ten of them for each water. It is nothing until something grows.
    pub fn score(&self) -> u32 {
        let grown = self.cells.iter().flatten().filter(|cell| **cell != 0).count();
        if grown > START { (grown as u32 + u32::from(self.drunk) * 10) * 10 } else { 0 }
    }

    /// Says whether it moved.
    pub fn go(&mut self, key: Key) -> bool {
        let Piece { x, y, .. } = self.piece;
        match key {
            Key::Left => self.piece.x = x.saturating_sub(1),
            Key::Right => self.piece.x = x + 1,
            Key::Up => self.piece.y = y.saturating_sub(1),
            Key::Down => self.piece.y = y + 1,
            Key::Ok | Key::Back => {}
        }
        self.piece.fit(self.field);
        (self.piece.x, self.piece.y) != (x, y)
    }

    /// It has to go on from the root that is there, and may not go where that one already goes.
    pub fn fits(&self) -> Fits {
        let (columns, rows) = self.field.size();
        let size = (usize::from(columns), usize::from(rows));
        let mut is_joined = false;
        for ((x, y), cell) in self.piece.cells() {
            let there = self.cell(x, y);
            if there & cell != 0 {
                return if self.swaps > 0 { Fits::Swap } else { Fits::End };
            }
            is_joined |= there != 0;
            is_joined |= [UP, DOWN, LEFT, RIGHT].into_iter().filter(|way| cell & way != 0).any(|way| {
                let next = next_to((x.into(), y.into()), way, size);
                next.is_some_and(|(x, y)| self.cells[y][x] & opposite(way) != 0)
            });
        }
        match is_joined {
            true => Fits::Place,
            false if self.swaps > 0 => Fits::Swap,
            false => Fits::End,
        }
    }

    pub fn press(&mut self, random: &mut Random) -> Done {
        let done = match self.fits() {
            Fits::End => return Done::Over,
            Fits::Swap => {
                self.swaps -= 1;
                Done::Swapped
            }
            Fits::Place => {
                for ((x, y), cell) in self.piece.cells() {
                    self.cells[usize::from(y)][usize::from(x)] |= cell;
                }
                Done::Grown { has_drunk: self.drink() }
            }
        };
        self.piece = Piece::new(self.piece.x, self.piece.y, random);
        self.piece.fit(self.field);
        done
    }

    /// Each water that the root got to is one more swap.
    fn drink(&mut self) -> bool {
        let before = self.drunk;
        for water in &mut self.water {
            if water.is_some_and(|(x, y)| self.cells[usize::from(y)][usize::from(x)] != 0) {
                *water = None;
                self.drunk += 1;
                self.swaps += 1;
            }
        }
        self.drunk > before
    }
}
