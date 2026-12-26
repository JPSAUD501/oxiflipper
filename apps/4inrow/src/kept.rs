// SPDX-License-Identifier: GPL-3.0-only

//! The score and the game that nobody finished yet, in a file of our own. Momentum's app keeps nothing, so there is no
//! format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::game::{COLUMNS, Game, Player};

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper 4 in a Row", versions: 1..=1, kind: () }];

pub struct Kept {
    pub game: Game,
    pub score: Score,
}

/// How many games each of the two has won.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Score {
    pub x: u16,
    pub o: u16,
}

impl Score {
    pub const fn add(&mut self, player: Player, games: u16) {
        let won = match player {
            Player::X => &mut self.x,
            Player::O => &mut self.o,
        };
        *won = won.saturating_add(games);
    }
}

/// Without a file, or with one that says something else, it is a new game with no score.
pub fn read(files: &mut dyn Files) -> Result<Kept, Trouble> {
    let mut start = Header::new(KINDS);
    let mut kept = Kept { game: Game::new(), score: Score::default() };
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        let value = field.value.beginning().trim();
        match field.key {
            "X" => kept.score.x = value.parse().unwrap_or(0),
            "O" => kept.score.o = value.parse().unwrap_or(0),
            "Columns" => kept.game = replay(value).unwrap_or(Game::new()),
            _ => {}
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(kept),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => {
            Ok(Kept { game: Game::new(), score: Score::default() })
        }
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Lets each piece fall again. None is that nobody could have played it so, or that it is over.
fn replay(columns: &str) -> Option<Game> {
    let mut game = Game::new();
    let is_right = columns.bytes().all(|digit| {
        let column = usize::from(digit).wrapping_sub(usize::from(b'1'));
        column < COLUMNS && game.drop(column)
    });
    (is_right && game.end().is_none()).then_some(game)
}

/// A game that is over is not kept, because its winner is in the score already.
pub fn save(files: &mut dyn Files, game: &Game, score: Score) -> Result<(), Trouble> {
    let drops = if game.end().is_some() { &[] } else { game.drops() };
    let mut digits = [0; 42];
    digits.iter_mut().zip(drops).for_each(|(digit, column)| *digit = b'1' + column);
    let columns = str::from_utf8(&digits[..drops.len()]).unwrap_or_default();
    let lines = [
        Line::Field("X", Data::Number(score.x.into())),
        Line::Field("O", Data::Number(score.o.into())),
        Line::Field("Columns", Data::Text(columns)),
    ];
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
}
