// SPDX-License-Identifier: GPL-3.0-only

//! The rules, as in Momentum. Up, down, left and right are those of landscape. In portrait the field lies on its side,
//! which is the business of who draws it and of who hears the keys.

pub const COLUMNS: u8 = 31;
pub const ROWS: u8 = 15;
/// How many cells the field has, and the file has room for.
pub const CELLS: usize = COLUMNS as usize * ROWS as usize;
/// A new snake.
pub const SHORTEST: usize = 7;
/// Who gets this far has won.
pub const LONGEST: usize = 464;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Cell {
    pub column: u8,
    pub row: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Up,
    Right,
    Down,
    Left,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Plays,
    /// It stands before a wall, or before itself in the endless mode. At a wall it has one step to turn.
    Blocked,
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stepped {
    On,
    Ate,
    /// At a wall. Nothing is lost yet.
    Stopped,
    /// In the endless mode it hurts nobody.
    Bumped,
    /// It bit itself, stayed at the wall, or is as long as it gets.
    Over,
}

pub struct Game {
    /// The head first. What comes after the length means nothing.
    pub cells: [Cell; CELLS],
    pub length: usize,
    pub goes: Way,
    /// The next turns, one for each step.
    turns: [Option<Way>; 2],
    pub fruit: Cell,
    pub state: State,
    pub is_endless: bool,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    pub const fn back(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }

    fn is_across(self, other: Self) -> bool {
        self != other && self != other.back()
    }
}

impl Cell {
    pub const fn new(column: u8, row: u8) -> Self {
        Self { column, row }
    }

    pub const fn is_inside(self) -> bool {
        self.column < COLUMNS && self.row < ROWS
    }

    fn next(self, way: Way) -> Option<Self> {
        let Self { column, row } = self;
        let cell = match way {
            Way::Up => Self { row: row.checked_sub(1)?, ..self },
            Way::Right => Self { column: column + 1, ..self },
            Way::Down => Self { row: row + 1, ..self },
            Way::Left => Self { column: column.checked_sub(1)?, ..self },
        };
        cell.is_inside().then_some(cell)
    }
}

impl Game {
    pub fn new(is_endless: bool) -> Self {
        let mut cells = [Cell::default(); CELLS];
        for (cell, column) in cells.iter_mut().zip((2..=8).rev()) {
            *cell = Cell::new(column, 6);
        }
        Self {
            cells,
            length: SHORTEST,
            goes: Way::Right,
            turns: [None; 2],
            fruit: Cell::new(18, 6),
            state: State::Plays,
            is_endless,
        }
    }

    pub fn body(&self) -> &[Cell] {
        &self.cells[..self.length]
    }

    /// How many fruits it ate.
    pub const fn score(&self) -> u16 {
        (self.length - SHORTEST) as u16
    }

    /// How much of the way to the longest snake it is, in tenths of a percent. Both divisions leave out the rest.
    pub const fn done(&self) -> u32 {
        const MOST: u32 = (LONGEST - SHORTEST) as u32;
        (self.score() as u32 * 10_000 / MOST + 5) / 10
    }

    pub const fn is_won(&self) -> bool {
        self.length >= LONGEST
    }

    /// The way that the person asked for last.
    pub fn wants(&self) -> Way {
        self.turns[0].unwrap_or(self.goes)
    }

    /// Only this counts, and no turn from before it, as in Momentum and in its file.
    pub fn want(&mut self, way: Way) {
        self.turns = [way.is_across(self.goes).then_some(way), None];
    }

    /// What an arrow asks for. Two quick turns are two turns, also when both come before the next step. In Momentum the
    /// first one is lost, and who wants to go back in the row beside runs on.
    pub fn turn(&mut self, way: Way) {
        match &mut self.turns {
            [first, None] if first.is_none_or(|first| first == way.back()) => {
                *first = way.is_across(self.goes).then_some(way);
            }
            [Some(first), second] if way.is_across(*first) => *second = Some(way),
            _ => {}
        }
    }

    /// `chance` is one of the numbers below the one that it gets.
    pub fn step(&mut self, chance: impl FnOnce(u32) -> u32) -> Stepped {
        self.goes = self.wants();
        self.turns = [self.turns[1], None];
        let Some(next) = self.cells[0].next(self.goes) else {
            if self.state == State::Plays {
                self.state = State::Blocked;
                return Stepped::Stopped;
            }
            return self.bump();
        };
        // The end of the tail counts too, though it would be gone by then.
        if self.body().contains(&next) {
            return self.bump();
        }
        self.state = State::Plays;
        let has_eaten = next == self.fruit;
        if has_eaten {
            self.length += 1;
            if self.is_won() {
                // It has no place to go, and its new cell is where its last one is.
                self.cells[self.length - 1] = self.cells[self.length - 2];
                self.state = State::Over;
                return Stepped::Over;
            }
        }
        self.cells.copy_within(..self.length - 1, 1);
        self.cells[0] = next;
        if !has_eaten {
            return Stepped::On;
        }
        let mut is_taken = [[false; COLUMNS as usize]; ROWS as usize];
        for cell in self.body() {
            is_taken[usize::from(cell.row)][usize::from(cell.column)] = true;
        }
        let all = (0..ROWS).flat_map(|row| (0..COLUMNS).map(move |column| Cell { column, row }));
        let place = chance((CELLS - self.length) as u32);
        let mut free = all.filter(|cell| !is_taken[usize::from(cell.row)][usize::from(cell.column)]);
        if let Some(cell) = free.nth(place as usize) {
            self.fruit = cell;
        }
        Stepped::Ate
    }

    fn bump(&mut self) -> Stepped {
        let (state, stepped) =
            if self.is_endless { (State::Blocked, Stepped::Bumped) } else { (State::Over, Stepped::Over) };
        self.state = state;
        stepped
    }
}

#[cfg(test)]
mod tests;
