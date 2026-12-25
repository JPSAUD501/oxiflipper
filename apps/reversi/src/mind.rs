// SPDX-License-Identifier: GPL-3.0-only

//! How the Flipper chooses a square. It thinks a few boards at a time, so the keys never wait for it.

use crate::game::{Board, Color};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    /// It plays as in Momentum's game, mistakes included: it looks four moves ahead, but takes two of its own for one
    /// after the other, and then two of the person.
    Easy,
    /// It looks one move ahead, then two, and so on for as many boards as it has the patience, each side in its turn.
    Hard,
}

/// What it thinks about, and how far it is.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and a game has one")]
pub enum Mind {
    Easy(Easy),
    Hard(Hard),
}

/// More than any board is worth.
const MOST: i32 = 1_000_000;
/// How many boards it looks at before the keys have a turn.
const AT_ONCE: u32 = 100;

/// What Momentum's game thinks of each square. It is the same from every side.
const WORTH: [[i32; 8]; 8] = [
    [100, -10, 10, 10, 10, 10, -10, 100],
    [-10, -20, -5, -5, -5, -5, -20, -10],
    [10, -5, 5, 1, 1, 5, -5, 10],
    [10, -5, 1, 0, 0, 1, -5, 10],
    [10, -5, 1, 0, 0, 1, -5, 10],
    [10, -5, 5, 1, 1, 5, -5, 10],
    [-10, -20, -5, -5, -5, -5, -20, -10],
    [100, -10, 10, 10, 10, 10, -10, 100],
];

/// The squares of each worth, so that a board is worth a few counts and not 64 looks.
const SQUARES: [(i32, u64); 7] = [
    (100, worth(100)),
    (10, worth(10)),
    (5, worth(5)),
    (1, worth(1)),
    (-5, worth(-5)),
    (-10, worth(-10)),
    (-20, worth(-20)),
];

const fn worth(this: i32) -> u64 {
    let (mut squares, mut at) = (0, 0);
    while at < 64 {
        if WORTH[at / 8][at % 8] == this {
            squares |= 1 << at;
        }
        at += 1;
    }
    squares
}

/// From the first one on, as Momentum goes through them: of two that are worth the same, the first one is taken.
fn each(mut squares: u64) -> impl Iterator<Item = u8> {
    core::iter::from_fn(move || {
        let square = (squares != 0).then(|| squares.trailing_zeros() as u8);
        squares &= squares.wrapping_sub(1);
        square
    })
}

/// What the board is worth for this color, by who has which squares.
fn places(board: Board, color: Color) -> i32 {
    let (own, others) = (board.of(color), board.of(color.other()));
    let count = |squares: u64| squares.count_ones() as i32;
    SQUARES.iter().map(|(worth, squares)| worth * (count(own & squares) - count(others & squares))).sum()
}

impl Mind {
    /// There has to be a square that this color may take.
    pub fn new(board: Board, color: Color, level: Level) -> Self {
        match level {
            Level::Easy => Self::Easy(Easy { board, color, left: board.allowed(color), look: None, best: None }),
            Level::Hard => Self::Hard(Hard::new(board, color)),
        }
    }

    /// Thinks a little further. None is that it is not done yet.
    pub fn think(&mut self) -> Option<u8> {
        match self {
            Self::Easy(easy) => easy.think(),
            Self::Hard(hard) => (0..AT_ONCE).find_map(|_| hard.step()),
        }
    }
}

pub struct Easy {
    board: Board,
    color: Color,
    /// Its moves that it did not look at yet.
    left: u64,
    look: Option<Look>,
    best: Option<Best>,
}

/// One of its moves, with those after it that are still to be looked at.
struct Look {
    square: u8,
    after: Board,
    /// Momentum's game looks for its own next moves here, and not for the answers.
    next: u64,
    /// What it is worth with the worst one so far.
    worth: i32,
}

struct Best {
    square: u8,
    worth: i32,
}

impl Easy {
    fn think(&mut self) -> Option<u8> {
        let mut seen = 0;
        while seen < AT_ONCE {
            let Some(look) = &mut self.look else {
                let Some(square) = each(self.left).next() else {
                    return self.best.as_ref().map(|best| best.square);
                };
                self.left &= self.left - 1;
                let after = self.board.with(square, self.color);
                let worth = if after.is_over() { places(after, self.color.other()) } else { MOST };
                self.look = Some(Look { square, after, next: after.allowed(self.color), worth });
                seen += 1;
                continue;
            };
            let best = self.best.as_ref().map_or(-MOST, |best| best.worth);
            // One that makes it no better than another move is enough.
            let is_enough = self.best.is_some() && look.worth <= best;
            match each(look.next).next() {
                Some(next) if !is_enough => {
                    look.next &= look.next - 1;
                    let after = look.after.with(next, self.color);
                    look.worth = look.worth.min(easy(after, 2, true, self.color.other(), -MOST, look.worth, &mut seen));
                }
                _ => {
                    if self.best.is_none() || look.worth > best {
                        self.best = Some(Best { square: look.square, worth: look.worth });
                    }
                    self.look = None;
                }
            }
        }
        None
    }
}

/// What a board is worth to Momentum's game. `player` is whose turn it takes it to be when it looks for the best one,
/// and the other one when it looks for the worst.
fn easy(board: Board, depth: u32, is_best: bool, player: Color, mut low: i32, mut high: i32, seen: &mut u32) -> i32 {
    *seen += 1;
    if depth == 0 || board.is_over() {
        return places(board, player);
    }
    let (mover, next) = if is_best { (player, player.other()) } else { (player.other(), player) };
    let mut found = if is_best { -MOST } else { MOST };
    for square in each(board.allowed(mover)) {
        let worth = easy(board.with(square, mover), depth - 1, !is_best, next, low, high, seen);
        if is_best {
            found = found.max(worth);
            low = low.max(worth);
        } else {
            found = found.min(worth);
            high = high.min(worth);
        }
        if high <= low {
            break;
        }
    }
    found
}

/// How many boards the hard one looks at before it moves, so nobody waits long for it.
const PATIENCE: u32 = 20_000;
/// It never looks further than this.
const DEEPEST: usize = 12;

/// It takes what is best when both sides do their best. It keeps the line of moves that it is in here and not in calls
/// inside calls, so it can stop after any board.
pub struct Hard {
    /// The boards on the way, from the one that it thinks about.
    line: [Node; DEEPEST],
    /// How many of the line are there.
    count: usize,
    /// How far it looks this time.
    depth: usize,
    seen: u32,
    /// The best so far, this time.
    found: u8,
    /// The best when it looked one move less ahead.
    best: u8,
}

/// A board with somebody to move. Between `low` and `high` what it is worth to them is exact, and outside of it is only
/// on the right side.
#[derive(Clone, Copy)]
struct Node {
    board: Board,
    color: Color,
    /// The moves that were not looked at yet.
    left: u64,
    /// The one that is looked at.
    square: u8,
    found: i32,
    low: i32,
    high: i32,
}

impl Hard {
    fn new(board: Board, color: Color) -> Self {
        let root = Node { board, color, left: board.allowed(color), square: 0, found: -MOST, low: -MOST, high: MOST };
        Self { line: [root; DEEPEST], count: 1, depth: 1, seen: 0, found: 0, best: 0 }
    }

    /// Looks at one more board. Some is that it is done.
    fn step(&mut self) -> Option<u8> {
        self.seen += 1;
        let node = &mut self.line[self.count - 1];
        let Some(square) = likely(node.left).filter(|_| node.low < node.high) else {
            let done = *node;
            if self.count > 1 {
                self.count -= 1;
                self.give(done.color, done.found);
                return None;
            }
            self.best = self.found;
            // Each move fills a square, so this far it saw every end.
            if self.depth == DEEPEST || self.depth >= done.board.empty().count_ones() as usize {
                return Some(self.best);
            }
            self.depth += 1;
            let left = done.board.allowed(done.color);
            self.line[0] = Node { left, found: -MOST, low: -MOST, ..done };
            return None;
        };
        if self.seen > PATIENCE {
            return Some(self.best);
        }
        node.left &= !(1 << square);
        node.square = square;
        let Node { color, low, high, .. } = *node;
        let board = node.board.with(square, color);
        let other = color.other();
        let (own, others) = (board.allowed(color), board.allowed(other));
        if own | others == 0 {
            self.give(color, 1000 * (board.count(color) as i32 - board.count(other) as i32));
        } else if self.count == self.depth {
            // Who has more to choose from is not made to give a corner away.
            self.give(color, places(board, color) + 5 * (own.count_ones() as i32 - others.count_ones() as i32));
        } else {
            // Who can do nothing leaves the turn where it was.
            self.line[self.count] = if others == 0 {
                Node { board, color, left: own, square, found: -MOST, low, high }
            } else {
                Node { board, color: other, left: others, square, found: -MOST, low: -high, high: -low }
            };
            self.count += 1;
        }
        None
    }

    /// The move that the last one of the line looks at is worth this to that color.
    fn give(&mut self, color: Color, worth: i32) {
        let node = &mut self.line[self.count - 1];
        let worth = if node.color == color { worth } else { -worth };
        if worth > node.found {
            node.found = worth;
            node.low = node.low.max(worth);
            if self.count == 1 {
                self.found = node.square;
            }
        }
    }
}

/// The one of these to look at first: the sooner a good one is found, the fewer of the others matter.
fn likely(squares: u64) -> Option<u8> {
    let best = SQUARES.iter().map(|(_, worth)| squares & worth).find(|squares| *squares != 0);
    each(best.unwrap_or(squares)).next()
}
