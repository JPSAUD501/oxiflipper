// SPDX-License-Identifier: GPL-3.0-only

//! The game that goes on, in the file of Momentum's app, and the level, in one of ours.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

use crate::{
    game::{Board, Color, Game, SIDE},
    mind::Level,
};

const GAME: &str = "reversi.save";
/// A byte for each square, who has the turn, the color of the person, the column and the row of the cursor, and whether
/// the game is over.
const SIZE: usize = 69;

const SETTINGS: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Reversi Settings", versions: 1..=1, kind: () }];
const LEVEL: &str = "Level";

/// The game that was not over yet, or a new one when there is none, or none that makes sense.
pub fn read(files: &mut dyn Files) -> Game {
    let mut bytes = [0; SIZE];
    match files.read(GAME, 0, &mut bytes) {
        Ok(SIZE) => from_bytes(&bytes).unwrap_or_else(Game::new),
        _ => Game::new(),
    }
}

pub fn write(files: &mut dyn Files, game: &Game) -> Result<(), Trouble> {
    let bytes = to_bytes(game);
    let mut rest = &bytes[..];
    files.save(GAME, Over::Itself, &mut |piece| {
        let (now, later) = rest.split_at(piece.len().min(rest.len()));
        piece[..now.len()].copy_from_slice(now);
        rest = later;
        now.len()
    })
}

fn color(byte: u8) -> Option<Color> {
    match byte as i8 {
        -1 => Some(Color::White),
        1 => Some(Color::Black),
        _ => None,
    }
}

fn byte(color: Color) -> u8 {
    match color {
        Color::White => -1_i8 as u8,
        Color::Black => 1,
    }
}

fn from_bytes(bytes: &[u8; SIZE]) -> Option<Game> {
    let (squares, &[turn, person, column, row, _]) = bytes.split_first_chunk::<64>()? else { return None };
    let mut board = Board { white: 0, black: 0 };
    for (at, square) in squares.iter().enumerate() {
        match color(*square) {
            Some(Color::White) => board.white |= 1 << at,
            Some(Color::Black) => board.black |= 1 << at,
            None if *square == 0 => {}
            None => return None,
        }
    }
    let cursor = (column < SIDE && row < SIDE).then(|| column * SIDE + row)?;
    let has_discs = board.white | board.black != 0;
    has_discs.then_some(Game { board, person: color(person)?, turn: color(turn)?, cursor })
}

fn to_bytes(game: &Game) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    for (at, square) in bytes[..64].iter_mut().enumerate() {
        if game.board.white >> at & 1 == 1 {
            *square = byte(Color::White);
        } else if game.board.black >> at & 1 == 1 {
            *square = byte(Color::Black);
        }
    }
    let is_over = u8::from(game.board.is_over());
    bytes[64..].copy_from_slice(&[byte(game.turn), byte(game.person), game.cursor / SIDE, game.cursor % SIDE, is_over]);
    bytes
}

/// As in Momentum when the file does not say it.
pub fn read_level(files: &mut dyn Files) -> Level {
    let mut start = Header::new(KINDS);
    let mut level = None;
    let result = read_lines::<64>(files, SETTINGS, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == LEVEL) {
            // Of two lines for the same, the first one counts.
            let is_hard = field.value.beginning().trim() == "Hard";
            level.get_or_insert(if is_hard { Level::Hard } else { Level::Easy });
        }
        Ok(())
    });
    level.filter(|_| result.is_ok() && start.missing().is_none()).unwrap_or(Level::Easy)
}

pub fn write_level(files: &mut dyn Files, level: Level) -> Result<(), Trouble> {
    let name = match level {
        Level::Easy => "Easy",
        Level::Hard => "Hard",
    };
    let line = Line::Field(LEVEL, Data::Text(name));
    save_lines(files, SETTINGS, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([line]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_momentum_is_read_and_written_as_it_is() {
        for case in oxiflipper_golden::open("apps/reversi").cases() {
            let file: [u8; SIZE] = case.hex("file").try_into().expect("a file of this size");
            let game = from_bytes(&file).expect("a game");
            let letter = |at: u32| match (game.board.white >> at & 1, game.board.black >> at & 1) {
                (0, 0) => '.',
                (0, _) => 'b',
                _ => 'w',
            };
            assert_eq!((0..64).map(letter).collect::<String>(), case.get("board"), "{}", case.name());
            assert_eq!(to_bytes(&game), file, "{}", case.name());
        }
    }
}
