// SPDX-License-Identifier: GPL-3.0-only

//! The round and the score, in a file of ours. Momentum's app keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

use crate::game::{Game, Mark, SQUARES};

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Tic Tac Toe", versions: 1..=1, kind: () }];

/// A new game when there is none, or none that makes sense.
pub fn read(files: &mut dyn Files) -> Game {
    let mut start = Header::new(KINDS);
    let mut game = Game::new();
    let mut is_whole = true;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field {
            let text = field.value.beginning().trim();
            is_whole &= match field.key {
                "Board" => board(text).map(|board| game.board = board).is_some(),
                "Turn" => mark(text).map(|turn| game.turn = turn).is_some(),
                "X" => text.parse().map(|won| game.x = won).is_ok(),
                "O" => text.parse().map(|won| game.o = won).is_ok(),
                _ => true,
            };
        }
        Ok(())
    });
    if result.is_ok() && start.missing().is_none() && is_whole { game } else { Game::new() }
}

pub fn write(files: &mut dyn Files, game: &Game) -> Result<(), Trouble> {
    let letters = game.board.map(|mark| mark.map_or(b'.', |mark| name(mark).as_bytes()[0]));
    let lines = [
        Line::Field("Board", Data::Text(str::from_utf8(&letters).unwrap_or_default())),
        Line::Field("Turn", Data::Text(name(game.turn))),
        Line::Field("X", Data::Number(game.x.into())),
        Line::Field("O", Data::Number(game.o.into())),
    ];
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
}

pub const fn name(mark: Mark) -> &'static str {
    match mark {
        Mark::X => "X",
        Mark::O => "O",
    }
}

fn mark(text: &str) -> Option<Mark> {
    [Mark::X, Mark::O].into_iter().find(|mark| name(*mark) == text)
}

fn board(text: &str) -> Option<[Option<Mark>; SQUARES]> {
    let letters: [u8; SQUARES] = text.as_bytes().try_into().ok()?;
    let is_known = letters.iter().all(|letter| b".XO".contains(letter));
    is_known.then(|| {
        letters.map(|letter| match letter {
            b'X' => Some(Mark::X),
            b'O' => Some(Mark::O),
            _ => None,
        })
    })
}
