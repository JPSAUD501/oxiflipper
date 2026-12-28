// SPDX-License-Identifier: GPL-3.0-only

//! The round and the score, in a file of ours. Momentum's app keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, NotSaved, Seen, Trouble, as_nothing, read_lines};

use crate::game::{Game, Mark, SQUARES};

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Tic Tac Toe", versions: 1..=1, kind: () }];

/// None when there is no game, or none that makes sense.
pub fn open(files: &mut dyn Files) -> (Option<Game>, Seen) {
    Seen::open(FILE, files, read)
}

fn read(files: &mut dyn Files) -> Result<Option<Game>, Trouble> {
    let mut start = Header::new(KINDS);
    let (mut squares, mut turn, mut x, mut o) = (None, None, None, None);
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field {
            // Of two lines for the same, the first one counts.
            let text = field.value.beginning().trim();
            match field.key {
                "Board" => _ = squares.get_or_insert_with(|| board(text)),
                "Turn" => _ = turn.get_or_insert_with(|| mark(text)),
                "X" => _ = x.get_or_insert_with(|| text.parse().ok()),
                "O" => _ = o.get_or_insert_with(|| text.parse().ok()),
                _ => {}
            }
        }
        Ok(())
    });
    let game = || Some(Game { board: squares??, turn: turn??, x: x??, o: o?? });
    as_nothing(result, if start.missing().is_none() { game() } else { None })
}

pub fn write(files: &mut dyn Files, seen: &mut Seen, game: &Game) -> Result<(), NotSaved> {
    let letters = game.board.map(|mark| mark.map_or(b'.', |mark| name(mark).as_bytes()[0]));
    let lines = [
        Line::Field("Board", Data::Text(str::from_utf8(&letters).unwrap_or_default())),
        Line::Field("Turn", Data::Text(name(game.turn))),
        Line::Field("X", Data::Number(game.x.into())),
        Line::Field("O", Data::Number(game.o.into())),
    ];
    seen.save_lines(files, header(KINDS[0].name, 1).into_iter().chain(lines))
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
