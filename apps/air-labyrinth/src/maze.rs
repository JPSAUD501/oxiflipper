// SPDX-License-Identifier: GPL-3.0-only

//! The walls. The first maze is Momentum's, and it is the only one there. The others are ours: each number gives the
//! same maze every time.

use oxiflipper_kit::Random;

/// A wall is made of squares of this many dots, and there are 64 by 32 of them.
pub const SQUARE: i32 = 2;
const ACROSS: usize = 64;
const DOWN: usize = 32;

/// A bit for each square that is a wall, the first of a row lowest.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Maze {
    rows: [u64; DOWN],
}

/// The cells of our mazes. One is three squares wide, with a wall on each side.
const COLUMNS: usize = 15;
const LINES: usize = 7;
const CELLS: usize = COLUMNS * LINES;
const PITCH: usize = 4;
/// Where the outer wall is.
const EDGE: usize = 1;

/// Whether it lies, the row and the column where it begins, and how long it is, all in squares.
const MOMENTUM: [(bool, usize, usize, usize); 32] = [
    (true, 12, 0, 3),
    (false, 3, 3, 17),
    (false, 23, 3, 6),
    (true, 3, 4, 57),
    (true, 28, 4, 56),
    (false, 4, 7, 5),
    (false, 12, 7, 13),
    (true, 8, 8, 34),
    (true, 12, 8, 42),
    (true, 24, 8, 8),
    (true, 16, 11, 8),
    (false, 17, 11, 4),
    (true, 20, 12, 22),
    (false, 6, 17, 2),
    (true, 24, 19, 15),
    (true, 16, 22, 16),
    (false, 4, 24, 1),
    (false, 21, 28, 2),
    (false, 6, 33, 2),
    (false, 13, 34, 3),
    (false, 17, 37, 11),
    (true, 16, 41, 14),
    (false, 20, 41, 5),
    (true, 20, 45, 12),
    (true, 24, 45, 12),
    (false, 4, 46, 2),
    (false, 9, 46, 3),
    (false, 6, 50, 3),
    (true, 12, 53, 7),
    (true, 8, 54, 6),
    (false, 4, 60, 19),
    (false, 26, 60, 6),
];

impl Maze {
    /// The maze with this number, from 1 on, and where the ball is in it at first, in dots.
    pub fn number(number: u32) -> (Self, (i32, i32)) {
        if number <= 1 { (Self::momentum(), (64, 28)) } else { Self::made(number) }
    }

    fn momentum() -> Self {
        let mut maze = Self { rows: [0; DOWN] };
        for (is_lying, row, column, length) in MOMENTUM {
            for at in 0..length {
                if is_lying { maze.set(row, column + at) } else { maze.set(row + at, column) }
            }
        }
        maze
    }

    /// Every cell can be reached, and in one way only. It goes from a cell on the left to a hole in the wall on the
    /// right.
    fn made(number: u32) -> (Self, (i32, i32)) {
        let mut random = Random::new(number.wrapping_mul(0x9e37_79b9));
        let mut maze = Self { rows: [0; DOWN] };
        for row in EDGE..=EDGE + LINES * PITCH {
            for column in EDGE..=EDGE + COLUMNS * PITCH {
                if (row - EDGE).is_multiple_of(PITCH) || (column - EDGE).is_multiple_of(PITCH) {
                    maze.set(row, column);
                }
            }
        }
        // It goes from cell to cell and opens the wall behind it, and back from where there is no new one.
        let mut seen = [false; CELLS];
        let mut way = [0; CELLS];
        let mut length = 1;
        seen[0] = true;
        while length > 0 {
            let cell = way[length - 1];
            let (line, column) = (cell / COLUMNS, cell % COLUMNS);
            let next = [
                (line > 0).then(|| cell - COLUMNS),
                (line + 1 < LINES).then_some(cell + COLUMNS),
                (column > 0).then(|| cell - 1),
                (column + 1 < COLUMNS).then_some(cell + 1),
            ];
            let mut next = next.map(|next| next.filter(|next| !seen[*next]));
            random.shuffle(&mut next);
            let Some(next) = next.into_iter().flatten().next() else {
                length -= 1;
                continue;
            };
            maze.open(cell.min(next), next.abs_diff(cell) == 1);
            seen[next] = true;
            way[length] = next;
            length += 1;
        }
        let mut line = || random.below(LINES as u32) as usize;
        let start = line();
        maze.open(line() * COLUMNS + COLUMNS - 1, true);
        // In the middle of the cell.
        let middle = (EDGE as i32 + 2) * SQUARE + 1;
        (maze, (middle, middle + (start * PITCH) as i32 * SQUARE))
    }

    fn set(&mut self, row: usize, column: usize) {
        if let Some(squares) = self.rows.get_mut(row) {
            *squares |= 1 << (column % ACROSS);
        }
    }

    /// Takes the wall of a cell away, the one on its right or the one under it.
    fn open(&mut self, cell: usize, is_right: bool) {
        let (row, column) = (EDGE + cell / COLUMNS * PITCH, EDGE + cell % COLUMNS * PITCH);
        for at in 1..PITCH {
            let (row, column) = if is_right { (row + at, column + PITCH) } else { (row + PITCH, column + at) };
            if let Some(squares) = self.rows.get_mut(row) {
                *squares &= !(1 << (column % ACROSS));
            }
        }
    }

    /// Whether there is a wall at this dot. There is none outside.
    pub fn is_wall(&self, x: i32, y: i32) -> bool {
        let (row, column) = (y.div_euclid(SQUARE), x.div_euclid(SQUARE));
        let squares = usize::try_from(row).ok().and_then(|row| self.rows.get(row));
        (0..ACROSS as i32).contains(&column) && squares.is_some_and(|squares| squares >> column & 1 == 1)
    }

    /// The left and the top of each square that is a wall, in dots.
    pub fn squares(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let all =
            (0..DOWN as i32).flat_map(|row| (0..ACROSS as i32).map(move |column| (column * SQUARE, row * SQUARE)));
        all.filter(|(x, y)| self.is_wall(*x, *y))
    }
}
