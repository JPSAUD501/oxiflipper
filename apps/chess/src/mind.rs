// SPDX-License-Identifier: GPL-3.0-only

//! How the Flipper chooses a move. It is the engine of smallchesslib: the same worth for each position, and the same
//! moves in the same order, so it plays as it does in Momentum. What is ours is that it thinks in pieces.

use crate::board::{Board, Color, Kind, Move, Moves, Piece, Position, bit, squares};

/// How many moves ahead it always looks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    One = 1,
    Two = 2,
    Three = 3,
}

/// A mate. No position is worth more.
const MOST: i16 = 32_600;
/// How many moves further it looks where something was just taken, or where there is a check.
const FURTHER: i8 = 3;
/// The deepest level, one more near the end of a game, and those above, without the first move.
const NODES: usize = Level::Three as usize + FURTHER as usize;
/// How many positions it looks at before the keys and the display have their turn.
const PIECE: usize = 100;
/// Of 256 times, how often a move that is as good as the best one so far takes its place.
const REPLACES: u8 = 160;

/// Looks for the move of the one who has the turn.
pub struct Mind {
    moves: Moves,
    /// How many moves there are, and how many of them were weighed.
    all: usize,
    weighed: usize,
    depth: i8,
    /// The move that is looked at.
    now: Option<Move>,
    best: Option<Move>,
    score: i16,
    /// What the position after that move is worth as it is.
    worth: i16,
    nodes: [Node; NODES],
    count: usize,
}

/// A position whose moves are looked at. What it says of its worth is for the one who has the turn in it.
struct Node {
    moves: Moves,
    depth: i8,
    /// Where something was taken on the way here.
    taken: Option<u8>,
    /// It is here only because of a check or of what was taken.
    is_further: bool,
    best: i16,
    /// What is worth less than this makes no difference, because there is something better on the way here.
    floor: i16,
    /// With more than this, the one before does not come here.
    limit: i16,
}

impl Mind {
    pub fn new(board: Board, level: Level) -> Self {
        let depth = level as i8 - 1 + i8::from(material(&board) < ENDGAME);
        let nodes = core::array::from_fn(|_| Node {
            moves: Moves::new(board),
            depth: 0,
            taken: None,
            is_further: false,
            best: 0,
            floor: 0,
            limit: 0,
        });
        let moves = Moves::new(board);
        let all = moves.clone().count();
        Self { moves, all, weighed: 0, depth, now: None, best: None, score: -MOST - 1, worth: 0, nodes, count: 0 }
    }

    /// Of all moves, how many percent it weighed.
    pub fn percent(&self) -> u8 {
        (self.weighed * 100 / self.all.max(1)) as u8
    }

    /// Thinks for a moment. There is an answer once it is done, and none at all when there is no move.
    ///
    /// `repeats` is whether the game is a draw with this board, because it was there before. `random` gives any number
    /// from 0 to 255.
    pub fn think(&mut self, repeats: impl Fn(&Board) -> bool, mut random: impl FnMut() -> u8) -> Option<Option<Move>> {
        for _ in 0..PIECE {
            if self.count > 0 {
                if let Some(value) = self.step() {
                    self.weigh(-value, &mut random);
                }
                continue;
            }
            let Some((by, board)) = self.moves.next() else { return Some(self.best) };
            self.now = Some(by);
            if repeats(&board) {
                self.weigh(0, &mut random);
                continue;
            }
            self.worth = worth(&board, board.position());
            if let Some(value) = self.enter(board, self.depth, -MOST - 2, 1 - self.score, None) {
                self.weigh(-value, &mut random);
            }
        }
        None
    }

    fn weigh(&mut self, score: i16, random: &mut impl FnMut() -> u8) {
        self.weighed += 1;
        if score > self.score || score == self.score && random() < REPLACES {
            (self.best, self.score) = (self.now, score);
        }
    }

    /// Looks at one more position. When that was the last one of the first move, it is known what that move is worth
    /// for the other one.
    fn step(&mut self) -> Option<i16> {
        let node = self.nodes.get_mut(self.count.checked_sub(1)?)?;
        let value = match node.moves.next() {
            Some((by, board)) => {
                let takes = node.moves.board.all() & bit(by.to) != 0;
                let goes_on = node.taken.is_none() || node.is_further || node.taken == Some(by.to);
                let (depth, floor, limit) = (node.depth - 1, -1 - node.limit, (-node.best).min(1 - node.floor));
                self.enter(board, depth, floor, limit, (takes && goes_on).then_some(by.to))?
            }
            None => {
                let (value, turn) = (node.best, node.moves.board.turn);
                self.count -= 1;
                self.nudged(value, turn)
            }
        };
        match self.count.checked_sub(1).and_then(|last| self.nodes.get_mut(last)) {
            Some(before) => {
                before.take(-value);
                None
            }
            None => Some(value),
        }
    }

    /// What this position is worth to the one who has the turn in it, or nothing yet when its moves are looked at first.
    ///
    /// smallchesslib only stops at a move when the one right before it is refuted. This also stops when something further
    /// up is, and looks at what takes something first. The one point of [`nudged`](Self::nudged) could turn two moves
    /// around that are as good as each other, so `floor` and `limit` leave that much between them, and the answers are
    /// the same.
    fn enter(&mut self, board: Board, depth: i8, floor: i16, limit: i16, taken: Option<u8>) -> Option<i16> {
        let position = board.position();
        let is_further = depth <= 0;
        let looks = !is_further || depth > -FURTHER && (taken.is_some() || position == Position::Check);
        if looks
            && matches!(position, Position::Normal | Position::Check)
            && let Some(node) = self.nodes.get_mut(self.count)
        {
            // What takes something is the best try, but further on it is also what has to be followed.
            let taking = board.side(board.turn.other());
            let moves = Moves::first_to(board, if is_further { !taking } else { taking });
            *node = Node { moves, depth, taken, is_further, best: -MOST, floor, limit };
            self.count += 1;
            return None;
        }
        Some(self.nudged(for_side(worth(&board, position), board.turn), board.turn))
    }

    /// Of two ways to the same good position the shorter one is worth more, and of two to the same bad one the longer.
    /// Without it, a game that is won would never end.
    fn nudged(&self, value: i16, turn: Color) -> i16 {
        if value > for_side(self.worth, turn) { value - 1 } else { value + 1 }
    }
}

impl Node {
    fn take(&mut self, value: i16) {
        if value > self.best {
            self.best = value;
            if value > self.limit {
                self.moves.stop();
            }
        }
    }
}

fn for_side(worth: i16, turn: Color) -> i16 {
    match turn {
        Color::White => worth,
        Color::Black => -worth,
    }
}

/// With no more than this on the board the kings come out, and it looks one move further.
const ENDGAME: i32 = 10_752;

const fn price(kind: Kind) -> i16 {
    match kind {
        Kind::Pawn => 256,
        Kind::Knight => 768,
        Kind::Bishop => 800,
        Kind::Rook => 1_280,
        Kind::Queen => 2_304,
        Kind::King => 0,
    }
}

const BY_PRICE: [Kind; 6] = [Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight, Kind::Pawn, Kind::King];

fn material(board: &Board) -> i32 {
    BY_PRICE.into_iter().map(|kind| board.of(kind).count_ones() as i32 * i32::from(price(kind))).sum()
}

/// d4, e4, d5 and e5.
const CENTER: u64 = 0x18_1800_0000;

/// What a position is worth without a look ahead: more than 0 is good for White.
pub fn worth(board: &Board, position: Position) -> i16 {
    let mut total = match position {
        Position::Mate => return for_side(-MOST, board.turn),
        Position::Stalemate | Position::Dead => return 0,
        Position::Check => for_side(-5, board.turn),
        Position::Normal => 0,
    };
    let is_endgame = material(board) <= ENDGAME;
    let pieces = [Color::White, Color::Black]
        .into_iter()
        .flat_map(|color| BY_PRICE.into_iter().map(move |kind| Piece { color, kind }));
    for piece in pieces {
        let mut value = 0;
        for square in squares(board.of(piece.kind) & board.side(piece.color)) {
            value += price(piece.kind);
            value += match piece.kind {
                Kind::King if is_endgame => king_in_endgame(square),
                Kind::King => king_at_home(square, piece.color),
                Kind::Pawn => pawn(board, square, piece.color),
                _ => 0,
            };
            if CENTER & bit(square) != 0 {
                value += 7;
            }
            let reach = board.reach(square, piece);
            if reach.count_ones() >= 4 {
                value += 10;
            }
            let attacked = reach & board.all();
            value += 3 * attacked.count_ones() as i16;
            // What could be won by taking the best of them, when it is worth more than what takes it. Only a part of it
            // counts, so that it is better to take it.
            if piece.color == board.turn
                && let Some(kind) = BY_PRICE.into_iter().find(|kind| board.of(*kind) & attacked != 0)
            {
                value += ((price(kind) - price(piece.kind)) / 4).max(0);
            }
        }
        total += for_side(value, piece.color);
    }
    total
}

fn king_in_endgame(square: u8) -> i16 {
    let is_inside = |place: u8| (2..=5).contains(&place);
    10 * (i16::from(is_inside(square % 8)) + i16::from(is_inside(square / 8)))
}

/// Best on its first row and near a corner, and worst there on the column of the queen.
fn king_at_home(square: u8, color: Color) -> i16 {
    let row = match color {
        Color::White => 0,
        Color::Black => 7,
    };
    match (square / 8 == row, square % 8) {
        (false, _) => 0,
        (true, 3) => 15,
        (true, 0..=2 | 6..) => 60,
        (true, _) => 30,
    }
}

/// How far it is, one more when no pawn of its own is ahead, and one more for each of its own that it stands beside to
/// the right, a row ahead or behind.
fn pawn(board: &Board, square: u8, color: Color) -> i16 {
    let is_own = |square: u8| board.of(Kind::Pawn) & board.side(color) & bit(square) != 0;
    let (row, ahead) = match color {
        Color::White => (square / 8, square + 8),
        Color::Black => (7 - square / 8, square.saturating_sub(8)),
    };
    let mut value = i16::from(row) + if is_own(ahead) { 0 } else { 3 };
    if square % 8 != 7 {
        value += 3 * (i16::from(is_own(square + 9)) + i16::from(is_own(square.saturating_sub(7))));
    }
    value
}

#[cfg(test)]
mod tests;
