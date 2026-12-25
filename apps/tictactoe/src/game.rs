// SPDX-License-Identifier: GPL-3.0-only

//! The rules, with no time and no display in them.

/// Three columns of three squares. The number of a square is its column times three, and then its row.
pub const SIDE: u8 = 3;
pub const SQUARES: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    X,
    O,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub board: [Option<Mark>; SQUARES],
    /// Who takes the next square. At the end of a round it is who took the last one, and they begin the next.
    pub turn: Mark,
    /// The rounds that each one won.
    pub x: u16,
    pub o: u16,
}

pub enum End {
    /// With the three squares that did it.
    Won(Mark, [u8; 3]),
    Drawn,
}

const LINES: [[u8; 3]; 8] =
    [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]];

impl Mark {
    pub const fn other(self) -> Self {
        match self {
            Self::X => Self::O,
            Self::O => Self::X,
        }
    }
}

impl Game {
    pub const fn new() -> Self {
        Self { board: [None; SQUARES], turn: Mark::X, x: 0, o: 0 }
    }

    /// How the round ended, when it did.
    pub fn end(&self) -> Option<End> {
        let won = LINES.into_iter().find_map(|line| {
            let [one, two, three] = line.map(|square| self.board[usize::from(square)]);
            one.filter(|_| one == two && two == three).map(|mark| End::Won(mark, line))
        });
        won.or_else(|| self.board.iter().all(Option::is_some).then_some(End::Drawn))
    }

    pub fn is_free(&self, square: u8) -> bool {
        self.board[usize::from(square)].is_none() && self.end().is_none()
    }

    /// Whoever has the turn takes this square, which is free.
    pub fn take(&mut self, square: u8) {
        self.board[usize::from(square)] = Some(self.turn);
        match self.end() {
            Some(End::Won(Mark::X, _)) => self.x = self.x.saturating_add(1),
            Some(End::Won(Mark::O, _)) => self.o = self.o.saturating_add(1),
            Some(End::Drawn) => {}
            None => self.turn = self.turn.other(),
        }
    }

    pub fn next_round(&mut self) {
        self.board = [None; SQUARES];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Momentum's clears the board as soon as a round ends, and ours leaves it there to be seen.
    #[test]
    fn rounds_go_as_in_momentum() {
        for case in oxiflipper_golden::open("apps/tictactoe").cases() {
            let mut game = Game::new();
            for (square, state) in case.get("squares").bytes().zip(case.get("states").split(' ')) {
                let square = square - b'0';
                if game.is_free(square) {
                    game.take(square);
                    if game.end().is_some() {
                        game.next_round();
                    }
                }
                let letter = |mark: Option<Mark>| mark.map_or(".".to_owned(), |mark| format!("{mark:?}"));
                let board: String = game.board.map(letter).concat();
                let ours = format!("{board}/{:?}/{}/{}", game.turn, game.x, game.o);
                assert_eq!(ours, state, "{}", case.name());
            }
        }
    }
}
