// SPDX-License-Identifier: GPL-3.0-only

//! A game: the board, what was on it before, and how it ends.

use crate::board::{Board, Color, Move, Piece, Position};

/// After as many moves of both sides without a pawn that moved or a piece that was taken, nobody wins any more.
const QUIET: u8 = 100;

#[derive(Clone, Debug)]
pub struct Game {
    pub board: Board,
    seen: Seen,
    /// The last moves, the newest one first.
    pub played: [Option<Played>; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Played {
    pub by: Move,
    pub piece: Piece,
    pub is_promotion: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Mate {
        winner: Color,
    },
    Stalemate,
    /// The same position was there three times.
    Repeated,
    Quiet,
    Dead,
}

/// The marks of the positions that can still come back.
#[derive(Clone, Debug)]
struct Seen {
    marks: [u64; QUIET as usize],
    count: usize,
}

impl Seen {
    fn new(board: &Board) -> Self {
        let mut seen = Self { marks: [0; QUIET as usize], count: 0 };
        seen.add(board);
        seen
    }

    fn add(&mut self, board: &Board) {
        if board.quiet == 0 {
            self.count = 0;
        }
        if let Some(place) = self.marks.get_mut(self.count) {
            *place = board.mark();
            self.count += 1;
        }
    }

    fn times(&self, board: &Board) -> usize {
        let mark = board.mark();
        self.marks.iter().take(self.count).filter(|seen| **seen == mark).count()
    }
}

impl Game {
    pub fn new(board: Board) -> Self {
        Self { seen: Seen::new(&board), board, played: [None; 3] }
    }

    pub fn take(&mut self, by: Move) {
        let Some(piece) = self.board.piece(by.from) else { return };
        let is_promotion = self.board.is_promotion(by.from, by.to);
        let [newest, before, _] = self.played;
        self.played = [Some(Played { by, piece, is_promotion }), newest, before];
        self.board = self.board.after(by);
        self.seen.add(&self.board);
    }

    /// Whether the game is a draw when this comes next, because it was there twice.
    pub fn repeats(&self, next: &Board) -> bool {
        next.quiet > 0 && self.seen.times(next) >= 2
    }

    pub fn end(&self) -> Option<End> {
        match self.board.position() {
            Position::Mate => Some(End::Mate { winner: self.board.turn.other() }),
            Position::Stalemate => Some(End::Stalemate),
            Position::Dead => Some(End::Dead),
            _ if self.seen.times(&self.board) >= 3 => Some(End::Repeated),
            _ if self.board.quiet >= QUIET => Some(End::Quiet),
            _ => None,
        }
    }
}
