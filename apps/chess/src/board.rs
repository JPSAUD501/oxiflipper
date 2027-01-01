// SPDX-License-Identifier: GPL-3.0-only

//! The rules of chess on one board. A square is a number from 0, which is a1, over 7, which is h1, to 63, which is h8.
//! A set of squares is a number with a bit for each.

use core::ops::Range;

use Color::{Black, White};
use Kind::{Bishop, King, Knight, Pawn, Queen, Rook};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    White,
    Black,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Piece {
    pub color: Color,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub from: u8,
    pub to: u8,
    /// What a pawn becomes on the last row. For every other move it says nothing.
    pub becomes: Kind,
}

/// What the one who has the turn is up against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Position {
    Normal,
    Check,
    Mate,
    Stalemate,
    /// Nobody can win with what is left.
    Dead,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    kinds: [u64; 6],
    white: u64,
    black: u64,
    pub turn: Color,
    /// Who may still castle to which side, by the bits below.
    rights: u8,
    /// The column of the pawn that just went two squares.
    passed: Option<u8>,
    /// How many moves of both sides there were since a pawn moved or a piece was taken.
    pub quiet: u8,
    /// As it is counted on paper: it goes up after Black.
    number: u16,
}

const SHORT: u8 = 1;
const LONG: u8 = 2;

const FIRST_ROW: u64 = 0xff;
const LAST_ROW: u64 = 0xff << 56;
const NOT_A: u64 = !0x0101_0101_0101_0101;
const NOT_H: u64 = !0x8080_8080_8080_8080;
/// a1 is one of them.
const DARK: u64 = 0xaa55_aa55_aa55_aa55;

/// Straight, and then diagonal. In each half the first two go up in number, and the last two down.
const WAYS: [(i32, i32); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
const STRAIGHT: Range<usize> = 0..4;
const DIAGONAL: Range<usize> = 4..8;

/// What a piece sees from this square in one of the straight directions when nothing is in its way.
const fn straight(way: usize, square: u8) -> u64 {
    let (square, row) = (square & 63, FIRST_ROW << (square & 56));
    match way {
        0 => row & !1 << square,
        1 => (!NOT_A & !FIRST_ROW) << square,
        2 => row & (bit(square) - 1),
        _ => (!NOT_H & !LAST_ROW) >> (63 - square),
    }
}

/// The same for the diagonal ones, which take longer to work out.
static DIAGONALS: [[u64; 64]; 4] = {
    let mut rays = [[0; 64]; 4];
    let mut way = 0;
    while way < 4 {
        let mut square = 0;
        while square < 64 {
            let (dx, dy) = WAYS[DIAGONAL.start + way];
            let (mut x, mut y) = (square as i32 % 8 + dx, square as i32 / 8 + dy);
            while x >= 0 && x < 8 && y >= 0 && y < 8 {
                rays[way][square] |= 1 << (y * 8 + x);
                (x, y) = (x + dx, y + dy);
            }
            square += 1;
        }
        way += 1;
    }
    rays
};

static KNIGHT: [u64; 64] = jumps([(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)]);
static KING: [u64; 64] = jumps(WAYS);

const fn jumps(by: [(i32, i32); 8]) -> [u64; 64] {
    let mut all = [0; 64];
    let mut square = 0;
    while square < 64 {
        let mut way = 0;
        while way < 8 {
            let (x, y) = (square as i32 % 8 + by[way].0, square as i32 / 8 + by[way].1);
            if x >= 0 && x < 8 && y >= 0 && y < 8 {
                all[square] |= 1 << (y * 8 + x);
            }
            way += 1;
        }
        square += 1;
    }
    all
}

pub fn first(set: u64) -> Option<u8> {
    (set != 0).then(|| set.trailing_zeros() as u8)
}

/// The squares of a set, from a1 on.
pub fn squares(mut set: u64) -> impl Iterator<Item = u8> {
    core::iter::from_fn(move || {
        let next = first(set)?;
        set &= set - 1;
        Some(next)
    })
}

pub const fn bit(square: u8) -> u64 {
    1 << (square & 63)
}

pub const fn is_dark(square: u8) -> bool {
    DARK & bit(square) != 0
}

fn at(table: &[u64; 64], square: u8) -> u64 {
    table[usize::from(square & 63)]
}

/// Up to the first piece in each direction, and with it.
fn slide(square: u8, all: u64, ways: Range<usize>) -> u64 {
    let mut seen = 0;
    for way in ways {
        let from = |square| {
            DIAGONALS.get(way.wrapping_sub(DIAGONAL.start)).map_or(straight(way, square), |rays| at(rays, square))
        };
        let ray = from(square);
        let there = ray & all;
        let behind = match there {
            0 => 0,
            _ if way % 4 < 2 => from(there.trailing_zeros() as u8),
            _ => from(63 - there.leading_zeros() as u8),
        };
        seen |= ray ^ behind;
    }
    seen
}

/// Where pawns take.
fn strikes(pawns: u64, color: Color) -> u64 {
    match color {
        White => (pawns & NOT_A) << 7 | (pawns & NOT_H) << 9,
        Black => (pawns & NOT_A) >> 9 | (pawns & NOT_H) >> 7,
    }
}

impl Color {
    pub fn other(self) -> Self {
        match self {
            White => Black,
            Black => White,
        }
    }

    /// The first square of the row that its king begins in.
    const fn home(self) -> u8 {
        match self {
            White => 0,
            Black => 56,
        }
    }

    const fn right(self, side: u8) -> u8 {
        match self {
            White => side,
            Black => side << 2,
        }
    }
}

impl Kind {
    const ALL: [Self; 6] = [Pawn, Knight, Bishop, Rook, Queen, King];
    /// What a pawn may become, the usual one first.
    pub const BETTER: [Self; 4] = [Queen, Rook, Bishop, Knight];

    fn letter(self) -> char {
        match self {
            Pawn => 'p',
            Knight => 'n',
            Bishop => 'b',
            Rook => 'r',
            Queen => 'q',
            King => 'k',
        }
    }
}

impl Board {
    pub fn new() -> Self {
        Self {
            kinds: [
                0x00ff_0000_0000_ff00,
                0x4200_0000_0000_0042,
                0x2400_0000_0000_0024,
                0x8100_0000_0000_0081,
                0x0800_0000_0000_0008,
                0x1000_0000_0000_0010,
            ],
            white: 0xffff,
            black: 0xffff << 48,
            turn: White,
            rights: 0b1111,
            passed: None,
            quiet: 0,
            number: 1,
        }
    }

    pub fn of(&self, kind: Kind) -> u64 {
        self.kinds[kind as usize]
    }

    pub fn side(&self, color: Color) -> u64 {
        match color {
            White => self.white,
            Black => self.black,
        }
    }

    pub fn all(&self) -> u64 {
        self.white | self.black
    }

    pub fn piece(&self, square: u8) -> Option<Piece> {
        let place = bit(square);
        let color = if self.white & place != 0 {
            White
        } else if self.black & place != 0 {
            Black
        } else {
            return None;
        };
        Kind::ALL.into_iter().find(|kind| self.of(*kind) & place != 0).map(|kind| Piece { color, kind })
    }

    fn put(&mut self, square: u8, piece: Piece) {
        self.kinds[piece.kind as usize] |= bit(square);
        match piece.color {
            White => self.white |= bit(square),
            Black => self.black |= bit(square),
        }
    }

    fn clear(&mut self, square: u8) {
        let rest = !bit(square);
        self.kinds.iter_mut().for_each(|kind| *kind &= rest);
        self.white &= rest;
        self.black &= rest;
    }

    fn is_attacked(&self, square: u8, by: Color) -> bool {
        let of = |kind: Kind| self.of(kind) & self.side(by);
        let queens = of(Queen);
        at(&KNIGHT, square) & of(Knight) != 0
            || strikes(bit(square), by.other()) & of(Pawn) != 0
            || at(&KING, square) & of(King) != 0
            || slide(square, self.all(), STRAIGHT) & (of(Rook) | queens) != 0
            || slide(square, self.all(), DIAGONAL) & (of(Bishop) | queens) != 0
    }

    fn is_in_check(&self, color: Color) -> bool {
        first(self.of(King) & self.side(color)).is_some_and(|king| self.is_attacked(king, color.other()))
    }

    /// Where a piece could go if its king did not matter, without castling.
    pub fn reach(&self, square: u8, piece: Piece) -> u64 {
        let (all, others) = (self.all(), !self.side(piece.color));
        match piece.kind {
            Pawn => self.pawn_reach(square, piece.color),
            Knight => at(&KNIGHT, square) & others,
            Bishop => slide(square, all, DIAGONAL) & others,
            Rook => slide(square, all, STRAIGHT) & others,
            Queen => (slide(square, all, STRAIGHT) | slide(square, all, DIAGONAL)) & others,
            King => at(&KING, square) & others,
        }
    }

    fn pawn_reach(&self, square: u8, color: Color) -> u64 {
        let (pawn, free) = (bit(square), !self.all());
        let ahead = |set: u64| match color {
            White => set << 8,
            Black => set >> 8,
        };
        let one = ahead(pawn) & free;
        let begins = match color {
            White => 1,
            Black => 6,
        };
        let two = if square / 8 == begins { ahead(one) & free } else { 0 };
        // The one that just went two squares is taken as if it had gone one.
        let pawns = self.of(Pawn) & self.side(color.other());
        let passed = self.passed.map_or(0, |column| match color {
            White if pawns & bit(32 + column) != 0 => bit(40 + column),
            Black if pawns & bit(24 + column) != 0 => bit(16 + column),
            _ => 0,
        });
        one | two | strikes(pawn, color) & (self.side(color.other()) | passed & free)
    }

    /// The same with castling. The king may be in check after it.
    fn tries(&self, square: u8, piece: Piece) -> u64 {
        let reach = self.reach(square, piece);
        if piece.kind == King { reach | self.castles(square, piece.color) } else { reach }
    }

    fn castles(&self, king: u8, color: Color) -> u64 {
        let home = color.home();
        let has = |side: u8| self.rights & color.right(side) != 0;
        if king != home + 4 || !(has(SHORT) || has(LONG)) || self.is_attacked(king, color.other()) {
            return 0;
        }
        let is_free = |between: u64| self.all() & (between << home) == 0;
        let is_rook = |square: u8| self.of(Rook) & self.side(color) & bit(square) != 0;
        let mut castles = 0;
        if has(SHORT) && is_free(0x60) && is_rook(home + 7) && !self.is_attacked(home + 5, color.other()) {
            castles |= bit(home + 6);
        }
        if has(LONG) && is_free(0x0e) && is_rook(home) && !self.is_attacked(home + 3, color.other()) {
            castles |= bit(home + 2);
        }
        castles
    }

    /// Where the piece on this square may go. Only those of the side that has the turn may.
    pub fn allowed(&self, from: u8) -> u64 {
        let Some(piece) = self.piece(from).filter(|piece| piece.color == self.turn) else { return 0 };
        let is_allowed = |to: &u8| !self.after(Move { from, to: *to, becomes: Queen }).is_in_check(self.turn);
        squares(self.tries(from, piece)).filter(is_allowed).fold(0, |set, to| set | bit(to))
    }

    /// Whether this is a pawn that gets to the last row, and so becomes something else.
    pub fn is_promotion(&self, from: u8, to: u8) -> bool {
        self.of(Pawn) & bit(from) != 0 && bit(to) & (FIRST_ROW | LAST_ROW) != 0
    }

    pub fn after(&self, by: Move) -> Self {
        let mut board = *self;
        let Some(piece) = self.piece(by.from) else { return board };
        let takes = self.all() & bit(by.to) != 0;
        board.passed = None;
        board.quiet = if takes || piece.kind == Pawn { 0 } else { self.quiet.saturating_add(1) };
        board.clear(by.from);
        if takes {
            board.clear(by.to);
        }
        let kind = if self.is_promotion(by.from, by.to) { by.becomes } else { piece.kind };
        board.put(by.to, Piece { kind, ..piece });

        match piece.kind {
            King => {
                board.rights &= !piece.color.right(SHORT | LONG);
                let rook = Piece { kind: Rook, ..piece };
                if by.to == by.from + 2 {
                    board.clear(by.to + 1);
                    board.put(by.to - 1, rook);
                } else if by.to + 2 == by.from {
                    board.clear(by.to - 2);
                    board.put(by.to + 1, rook);
                }
            }
            Pawn if by.from.abs_diff(by.to) == 16 => board.passed = Some(by.from % 8),
            Pawn if by.from % 8 != by.to % 8 && !takes => board.clear(by.from / 8 * 8 + by.to % 8),
            _ => {}
        }
        for color in [White, Black] {
            for (side, corner) in [(SHORT, color.home() + 7), (LONG, color.home())] {
                if by.from == corner || by.to == corner {
                    board.rights &= !color.right(side);
                }
            }
        }
        if self.turn == Black {
            board.number = self.number.saturating_add(1);
        }
        board.turn = self.turn.other();
        board
    }

    pub fn position(&self) -> Position {
        let can_move = Moves::new(*self).next().is_some();
        match (self.is_in_check(self.turn), can_move) {
            (true, true) => Position::Check,
            (true, false) => Position::Mate,
            (false, false) => Position::Stalemate,
            (false, true) if self.is_dead() => Position::Dead,
            (false, true) => Position::Normal,
        }
    }

    /// Two kings with one light piece, or with bishops that all go on squares of the same color.
    fn is_dead(&self) -> bool {
        if self.of(Pawn) | self.of(Rook) | self.of(Queen) != 0 {
            return false;
        }
        let bishops = self.of(Bishop);
        match self.of(Knight).count_ones() {
            0 => bishops & DARK == 0 || bishops & !DARK == 0,
            1 => bishops == 0,
            _ => false,
        }
    }

    /// The same position gives the same number. One where a pawn may be taken because it went two squares is another
    /// than the same where it may not.
    pub fn mark(&self) -> u64 {
        let is_in_passing = |(by, _): &(Move, Self)| {
            self.of(Pawn) & bit(by.from) != 0 && by.from % 8 != by.to % 8 && self.all() & bit(by.to) == 0
        };
        let passed = self.passed.filter(|_| Moves::new(*self).any(|item| is_in_passing(&item)));
        let rest = u64::from(self.rights)
            | u64::from(self.turn == White) << 4
            | passed.map_or(0, |column| u64::from(column) + 1) << 8;
        // FNV-1a, a whole number at a time, with its high bits brought down.
        self.kinds.iter().chain([&self.white, &rest]).fold(0xcbf2_9ce4_8422_2325, |mark, part| {
            let mark = (mark ^ part).wrapping_mul(0x0000_0100_0000_01b3);
            mark ^ mark >> 29
        })
    }

    /// From the notation of Forsyth and Edwards, which is what the other firmware saves. None is for a text that is no
    /// game which can go on.
    pub fn from_fen(text: &str) -> Option<Self> {
        let mut words = text.split_ascii_whitespace();
        let mut board = Self { kinds: [0; 6], white: 0, black: 0, rights: 0, ..Self::new() };
        let color_of = |letter: char| if letter.is_ascii_uppercase() { White } else { Black };
        let mut rows = words.next()?.split('/');
        for row in (0..8).rev() {
            let mut column = 0_u8;
            for letter in rows.next()?.chars() {
                if let Some(free) = letter.to_digit(10) {
                    column = column.saturating_add(free as u8);
                } else {
                    let kind = Kind::ALL.into_iter().find(|kind| kind.letter() == letter.to_ascii_lowercase())?;
                    if column >= 8 {
                        return None;
                    }
                    board.put(row * 8 + column, Piece { color: color_of(letter), kind });
                    column += 1;
                }
            }
            if column != 8 {
                return None;
            }
        }
        board.turn = match words.next()? {
            "w" => White,
            "b" => Black,
            _ => return None,
        };
        for letter in words.next().unwrap_or_default().chars() {
            board.rights |= match letter.to_ascii_lowercase() {
                'k' => color_of(letter).right(SHORT),
                'q' => color_of(letter).right(LONG),
                _ => 0,
            };
        }
        board.passed = words.next().and_then(|square| match square.as_bytes() {
            [column @ b'a'..=b'h', _] => Some(column - b'a'),
            _ => None,
        });
        board.quiet = words.next().and_then(|number| number.parse().ok()).unwrap_or(0);
        board.number = words.next().and_then(|number| number.parse().ok()).unwrap_or(1);

        // One king, and no more of the others than its eight pawns can have become.
        let is_side = |color: Color| {
            let more = |kind: Kind, first: u32| (board.of(kind) & board.side(color)).count_ones().saturating_sub(first);
            board.of(King) & board.side(color) != 0
                && more(King, 1) == 0
                && more(Pawn, 0) + more(Knight, 2) + more(Bishop, 2) + more(Rook, 2) + more(Queen, 1) <= 8
        };
        let is_game = rows.next().is_none()
            && is_side(White)
            && is_side(Black)
            && board.of(Pawn) & (FIRST_ROW | LAST_ROW) == 0
            && !board.is_in_check(board.turn.other());
        is_game.then_some(board)
    }

    /// The same text, letter by letter.
    pub fn to_fen(self, mut put: impl FnMut(char)) {
        for row in (0..8).rev() {
            let mut free = 0;
            for square in row * 8..row * 8 + 8 {
                let piece = self.piece(square);
                if free > 0 && piece.is_some() {
                    put(digit(free));
                    free = 0;
                }
                match piece {
                    Some(Piece { color: White, kind }) => put(kind.letter().to_ascii_uppercase()),
                    Some(Piece { color: Black, kind }) => put(kind.letter()),
                    None => free += 1,
                }
            }
            if free > 0 {
                put(digit(free));
            }
            put(if row > 0 { '/' } else { ' ' });
        }
        put(if self.turn == White { 'w' } else { 'b' });
        put(' ');
        for (at, letter) in "KQkq".chars().enumerate() {
            if self.rights >> at & 1 != 0 {
                put(letter);
            }
        }
        if self.rights == 0 {
            put('-');
        }
        put(' ');
        match self.passed {
            Some(column) => {
                put(char::from(b'a' + column));
                put(if self.turn == White { '6' } else { '3' });
            }
            None => put('-'),
        }
        for number in [u16::from(self.quiet), self.number] {
            put(' ');
            for size in [10_000, 1_000, 100, 10, 1] {
                if number >= size || size == 1 {
                    put(digit((number / size % 10) as u8));
                }
            }
        }
    }
}

fn digit(number: u8) -> char {
    char::from(b'0' + number)
}

/// All moves that are allowed, with the board after each: by the square that they leave, and then by the one that they
/// go to. A pawn becomes a queen in them.
#[derive(Clone, Debug)]
pub struct Moves {
    pub board: Board,
    /// Those that did not make all of their moves yet, the next one first.
    left: u64,
    /// Where that one still goes. None is that it was not looked at.
    to: Option<u64>,
    /// Only the moves to these squares are given, and then all of them again to these.
    only: u64,
    then: u64,
}

impl Moves {
    pub fn new(board: Board) -> Self {
        Self { board, left: board.side(board.turn), to: None, only: !0, then: 0 }
    }

    /// First those to these squares, and then the others.
    pub fn first_to(board: Board, targets: u64) -> Self {
        Self { only: targets, then: !targets, ..Self::new(board) }
    }

    /// There are none after this.
    pub fn stop(&mut self) {
        (self.left, self.then) = (0, 0);
    }
}

impl Iterator for Moves {
    type Item = (Move, Board);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let Some(from) = first(self.left) else {
                if self.then == 0 {
                    return None;
                }
                (self.only, self.then, self.left) = (self.then, 0, self.board.side(self.board.turn));
                continue;
            };
            let targets = match self.to {
                Some(targets) => targets,
                None => self.board.piece(from).map_or(0, |piece| self.board.tries(from, piece)) & self.only,
            };
            let Some(to) = first(targets) else {
                (self.left, self.to) = (self.left & (self.left - 1), None);
                continue;
            };
            self.to = Some(targets & (targets - 1));
            let by = Move { from, to, becomes: Queen };
            let after = self.board.after(by);
            if !after.is_in_check(self.board.turn) {
                return Some((by, after));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_that_is_no_game_is_refused() {
        for text in [
            "",
            "not a game",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP w KQkq - 0 1",
            "rnbqkbnr/pppppppp/9/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR/8 w KQkq - 0 1",
            "rnbqkbnr/pppppppp/99999999999999999999999999999999999/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "rnbqkbnrr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1BNR w kq - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKKBNR w kq - 0 1",
            "rnbqkbnP/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
            "4k3/pppppppp/8/8/8/QQ6/PPPPPPPP/RNBQKBNR w KQ - 0 1",
        ] {
            assert_eq!(Board::from_fen(text), None, "{text}");
        }
    }
}
