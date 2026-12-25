// SPDX-License-Identifier: GPL-3.0-only

//! The rules of Geode. Places and speeds are in sixteenths of a dot.

use oxiflipper_arcade::{ACROSS, ALONG};

pub const COLUMNS: usize = 8;
pub const ROWS: usize = 10;
/// The size of a cell, and where the first one is.
pub const LENGTH: i32 = 8;
pub const BREADTH: i32 = 5;
pub const START: i32 = 48;
pub const EDGE: i32 = 1;
/// From the middle of the mirror to its end.
pub const REACH: i32 = 7;
/// The spark meets the mirror here.
pub const MIRROR: i32 = 4;

const DOT: i32 = 16;
const SPARKS: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Empty,
    Crystal,
    Shell,
    /// Shell that was hit once.
    Cracked,
    /// The stage ends when it breaks.
    Core,
}

pub struct Geode {
    pub cells: [[Cell; ROWS]; COLUMNS],
    pub mirror: i32,
    pub moving: i32,
    spark: (i32, i32),
    speed: (i32, i32),
    /// The spark waits on the mirror.
    pub is_waiting: bool,
    pub sparks: u8,
    pub stage: u16,
    pub score: u16,
}

/// What a geode is made of. Each stage has another form, and after the last one they come again, faster.
fn cell(stage: u16, column: usize, row: usize) -> Cell {
    // Twice the way from the middle, so that it is a whole number.
    let (x, y) = (2 * column as i32 - 7, 2 * row as i32 - 9);
    if matches!((column, row), (4, 4 | 5)) {
        return Cell::Core;
    }
    let (far, limit) = match stage % 4 {
        0 => (x * x + y * y, 66),
        1 => (6 * (x.abs() + y.abs()), 60),
        2 => (x * x + (y.abs() - 4).pow(2) * 3, 60),
        _ => ((x + y).pow(2) / 2 + (x - y).pow(2), 90),
    };
    if far > limit {
        Cell::Empty
    } else if far * 5 > limit * 3 {
        Cell::Shell
    } else if (column + row + usize::from(stage)).is_multiple_of(2) {
        Cell::Crystal
    } else {
        Cell::Empty
    }
}

impl Geode {
    pub fn new() -> Self {
        Self {
            cells: Self::cells(0),
            mirror: ACROSS / 2,
            moving: 0,
            spark: (0, 0),
            speed: (0, 0),
            is_waiting: true,
            sparks: SPARKS,
            stage: 0,
            score: 0,
        }
    }

    fn cells(stage: u16) -> [[Cell; ROWS]; COLUMNS] {
        core::array::from_fn(|column| core::array::from_fn(|row| cell(stage, column, row)))
    }

    /// Where the spark is, in dots.
    pub fn spark(&self) -> (i32, i32) {
        if self.is_waiting { (MIRROR, self.mirror) } else { (self.spark.0 / DOT, self.spark.1 / DOT) }
    }

    pub fn throw(&mut self) {
        if self.is_waiting {
            self.spark = (MIRROR * DOT, self.mirror * DOT);
            // To the side with more room, so that the first one never goes straight.
            let aside = if self.mirror < ACROSS / 2 { 12 } else { -12 };
            self.speed = (self.pace(), aside);
            self.is_waiting = false;
        }
    }

    fn pace(&self) -> i32 {
        30 + 3 * i32::from(self.stage.min(8))
    }

    /// Breaks what is there, and says whether something was.
    fn hit(&mut self) -> bool {
        let (along, across) = (self.spark.0 / DOT - START, self.spark.1 / DOT - EDGE);
        let (Ok(along), Ok(across)) = (usize::try_from(along), usize::try_from(across)) else { return false };
        let (column, row) = (along / LENGTH as usize, across / BREADTH as usize);
        let Some(cell) = self.cells.get_mut(column).and_then(|cells| cells.get_mut(row)) else { return false };
        let (after, points) = match *cell {
            Cell::Empty => return false,
            Cell::Shell => (Cell::Cracked, 0),
            Cell::Cracked => (Cell::Empty, 1),
            Cell::Crystal => (Cell::Empty, 2),
            Cell::Core => (Cell::Empty, 10),
        };
        let is_core = *cell == Cell::Core;
        *cell = after;
        self.score = self.score.saturating_add(points);
        if is_core {
            self.stage = self.stage.saturating_add(1);
            self.cells = Self::cells(self.stage);
            self.is_waiting = true;
        }
        true
    }

    /// Whether the game goes on.
    pub fn step(&mut self) -> bool {
        self.mirror = (self.mirror + 2 * self.moving).clamp(REACH, ACROSS - 1 - REACH);
        if self.is_waiting {
            return true;
        }
        // One way after the other, so that it is known which side of a cell was hit.
        let before = self.spark.0;
        self.spark.0 += self.speed.0;
        if self.spark.0 >= (ALONG - 2) * DOT || self.hit() {
            self.spark.0 = before;
            self.speed.0 = -self.speed.0;
        }
        if self.is_waiting {
            return true;
        }
        let before = self.spark.1;
        self.spark.1 += self.speed.1;
        if !(DOT..(ACROSS - 1) * DOT).contains(&self.spark.1) || self.hit() {
            self.spark.1 = before;
            self.speed.1 = -self.speed.1;
        }
        if !self.is_waiting && self.speed.0 < 0 && self.spark.0 <= MIRROR * DOT {
            let off = self.spark.1 / DOT - self.mirror;
            if off.abs() <= REACH + 1 {
                self.speed = (self.pace(), 4 * off);
            } else if self.spark.0 < 0 {
                self.sparks -= 1;
                self.is_waiting = true;
            }
        }
        self.sparks > 0
    }
}
