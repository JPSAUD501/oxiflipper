// SPDX-License-Identifier: GPL-3.0-only

//! The tiles, the moves and the time, with no display and no card in them.

use oxiflipper_kit::Random;

/// How many tiles are side by side.
pub const SIDE: usize = 4;
const PLACES: usize = SIDE * SIDE;
const GAP: u8 = 0;

/// The way that a tile goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The tiles in rows from the top left, with 0 for the gap. Each is there once, and there is a way to put them in order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Board([u8; PLACES]);

impl Board {
    pub fn new(tiles: [u8; PLACES]) -> Option<Self> {
        let seen = tiles.iter().filter(|tile| usize::from(**tile) < PLACES).fold(0u16, |seen, tile| seen | 1 << tile);
        (seen == u16::MAX && can_be_solved(&tiles)).then_some(Self(tiles))
    }

    /// Any board but the solved one, each as likely as the others.
    fn deal(random: &mut Random) -> Self {
        let mut tiles = core::array::from_fn(|at| at as u8);
        loop {
            random.shuffle(&mut tiles);
            if let Some(board) = Self::new(tiles).filter(|board| !board.is_solved()) {
                return board;
            }
        }
    }

    pub const fn tiles(&self) -> &[u8; PLACES] {
        &self.0
    }

    pub fn is_solved(&self) -> bool {
        self.0.iter().zip(1..PLACES as u8).all(|(tile, right)| *tile == right)
    }

    /// Moves the tile beside the gap into it, and says where that tile is now. None is that no tile can go this way.
    fn slide(&mut self, way: Way) -> Option<usize> {
        let gap = self.0.iter().position(|tile| *tile == GAP)?;
        let (row, column) = (gap / SIDE, gap % SIDE);
        let tile = match way {
            Way::Up if row + 1 < SIDE => gap + SIDE,
            Way::Down if row > 0 => gap - SIDE,
            Way::Left if column + 1 < SIDE => gap + 1,
            Way::Right if column > 0 => gap - 1,
            _ => return None,
        };
        self.0.swap(gap, tile);
        Some(gap)
    }
}

/// How many pairs of tiles are in the wrong order, and the row of the gap: a move to the side changes neither, and one
/// up or down changes both by an odd number. So a sum that is odd stays odd, and on the solved board it is.
fn can_be_solved(tiles: &[u8; PLACES]) -> bool {
    let wrong = |at: usize| tiles[at + 1..].iter().filter(|after| **after != GAP && **after < tiles[at]).count();
    let pairs: usize = (0..PLACES).map(wrong).sum();
    let row = tiles.iter().position(|tile| *tile == GAP).unwrap_or(0) / SIDE;
    (pairs + row) % 2 == 1
}

#[derive(Clone)]
pub struct Game {
    pub board: Board,
    pub moves: u16,
    /// In [`Game::STEP`]s, as the file has it.
    pub time: u32,
    /// Until when the time is counted. None is that it stands still.
    counted: Option<u32>,
}

impl Game {
    /// In milliseconds.
    const STEP: u32 = 50;
    const SECOND: u32 = 1000 / Self::STEP;

    pub const fn new(board: Board, moves: u16, time: u32) -> Self {
        Self { board, moves, time, counted: None }
    }

    pub fn deal(random: &mut Random) -> Self {
        Self::new(Board::deal(random), 0, 0)
    }

    /// The place where the tile is now, when one could go this way. The time begins with the first one that does, and
    /// ends with the last.
    pub fn slide(&mut self, way: Way, now: u32) -> Option<usize> {
        self.count(now);
        let place = self.board.slide(way);
        self.moves = self.moves.saturating_add(place.is_some().into());
        if self.board.is_solved() {
            self.counted = None;
        } else {
            self.go_on(now);
        }
        place
    }

    /// The time goes on, unless the game did not begin yet.
    pub fn go_on(&mut self, now: u32) {
        if self.moves > 0 {
            self.counted.get_or_insert(now);
        }
    }

    /// The time stands still.
    pub fn stop(&mut self) {
        self.counted = None;
    }

    pub fn count(&mut self, now: u32) {
        if let Some(counted) = &mut self.counted {
            let steps = now.wrapping_sub(*counted) / Self::STEP;
            self.time = self.time.saturating_add(steps);
            *counted = counted.wrapping_add(steps * Self::STEP);
        }
    }

    pub const fn seconds(&self) -> u32 {
        self.time / Self::SECOND
    }

    /// When another second is over.
    pub fn next_second(&self) -> Option<u32> {
        Some(self.counted?.wrapping_add((Self::SECOND - self.time % Self::SECOND) * Self::STEP))
    }
}

#[cfg(test)]
mod tests;
