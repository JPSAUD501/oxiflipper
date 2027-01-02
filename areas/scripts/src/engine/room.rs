// SPDX-License-Identifier: GPL-3.0-only

//! Who has which part of the memory of a script.
//!
//! ```text
//! | the script ->                free |  a piece  |   | a piece | a piece |
//! ```
//!
//! The code that comes for a script lies at the end, one piece before the other, and the script has all that is before the
//! first of them. A piece cannot move. When another one comes and there is no gap for it, those that the script can do without
//! go, the one that came first before the others, and the script gives of what it does not use.

use super::machine::{CanGo, Extra};

/// Where a piece starts, and how many bytes it has.
#[derive(Clone, Copy)]
struct Piece {
    extra: Extra,
    at: usize,
    size: usize,
}

/// The memory of a script and of what comes for it.
#[derive(Clone, Copy)]
pub struct Room {
    size: usize,
    /// The last one that came is at the end.
    pieces: [Option<Piece>; Self::MOST],
}

impl Room {
    /// The most pieces at a time. A script that asks for all that there is has fewer.
    pub const MOST: usize = 16;

    pub const fn new(size: usize) -> Self {
        Self { size, pieces: [None; Self::MOST] }
    }

    fn all(&self) -> impl Iterator<Item = Piece> {
        self.pieces.iter().copied().flatten()
    }

    /// How much of it the script has.
    pub fn script(&self) -> usize {
        self.all().map(|piece| piece.at).min().unwrap_or(self.size)
    }

    /// Finds a place for a piece with so many bytes, beside a script that holds so many. `goes` hears of each that is not
    /// there any more for that. Whoever fills the place says so with [`Room::put`].
    pub fn find(&mut self, size: usize, held: usize, can_go: CanGo<'_>, goes: &mut dyn FnMut(Extra)) -> Option<usize> {
        // What a script works with beside what it holds. With less it still goes on, but looks for memory all the time.
        let (good, least) = (held + held / 4 + 1024, held + 256);
        loop {
            if let Some(at) = self.gap(size, good) {
                return Some(at);
            }
            let Some(gone) = self.lets_go(can_go) else { return self.gap(size, least) };
            goes(gone);
        }
    }

    /// Lets go of the first piece that can go, if one can.
    pub fn lets_go(&mut self, can_go: CanGo<'_>) -> Option<Extra> {
        let first = self.pieces.iter().position(|one| one.is_some_and(|one| can_go(one.extra)))?;
        let gone = self.pieces[first].take()?;
        self.pieces[first..].rotate_left(1);
        Some(gone.extra)
    }

    /// This piece is there now.
    pub fn put(&mut self, extra: Extra, at: usize, size: usize) {
        if let Some(free) = self.pieces.iter_mut().find(|one| one.is_none()) {
            *free = Some(Piece { extra, at, size });
        }
    }

    /// The last place for so many bytes that is not over a piece, nor over the first `script` bytes.
    fn gap(&self, size: usize, script: usize) -> Option<usize> {
        self.pieces.iter().find(|one| one.is_none())?;
        let ends = self.all().map(|piece| piece.at).chain([self.size]);
        let places = ends.filter_map(|end| end.checked_sub(size).filter(|at| *at >= script));
        places.filter(|at| self.all().all(|piece| at + size <= piece.at || piece.at + piece.size <= *at)).max()
    }
}
