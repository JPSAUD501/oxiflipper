// SPDX-License-Identifier: GPL-3.0-only

//! The best score, and the game that is not over yet. Momentum's Roots of Life keeps nothing, so there is no format to
//! follow.

use oxiflipper_files::{Data, Error, Fault as Wrong, Header, Kind, Line, Part, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::game::{Cell, DOWN, Field, Game, LARGEST, LEFT, MOST_WATER, Piece, RIGHT, UP};

const BEST_FILE: &str = "best.txt";
const BEST: &[Kind<()>] = &[Kind { name: "Oxiflipper Roots of Life Best", versions: 1..=1, kind: () }];
const GAME_FILE: &str = "game.txt";
const GAME: &[Kind<()>] = &[Kind { name: "Oxiflipper Roots of Life Game", versions: 1..=1, kind: () }];

/// All that a cell can have.
const ANY: Cell = UP | DOWN | LEFT | RIGHT;

/// Zero when there is none yet, or when what the file says is not one.
pub fn read_best(files: &mut dyn Files) -> Result<u32, Trouble> {
    let mut start = Header::new(BEST);
    let mut best = 0;
    let result = read_lines::<64>(files, BEST_FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Score") {
            best = field.value.beginning().trim().parse().unwrap_or(0);
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(best),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(0),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Saves it when it is more than what the card has, and gives the one that is there then. The card is asked again,
/// because the one that was in when the app opened may be another one.
pub fn keep_best(files: &mut dyn Files, score: u32) -> Result<u32, Trouble> {
    let best = read_best(files)?;
    if score <= best {
        return Ok(best);
    }
    let count = Line::Field("Score", Data::Number(score));
    save_lines(files, BEST_FILE, Over::Itself, header(BEST[0].name, 1).into_iter().chain([count]))?;
    Ok(score)
}

pub fn save_game(files: &mut dyn Files, game: &Game) -> Result<(), Trouble> {
    let (columns, rows) = game.field.size();
    let size = [columns, rows].map(u32::from);
    let piece = [game.piece.x, game.piece.y, game.piece.width, game.piece.height].map(u32::from);
    let mut water = [0; 2 * MOST_WATER];
    let mut numbers = 0;
    for number in game.water.iter().flatten().flat_map(|(x, y)| [*x, *y]) {
        water[numbers] = number.into();
        numbers += 1;
    }
    let lines = [
        Line::Field("Size", Data::Numbers(&size)),
        Line::Field("Swaps", Data::Number(game.swaps.into())),
        Line::Field("Drunk", Data::Number(game.drunk.into())),
        Line::Field("Water", Data::Numbers(&water[..numbers])),
        Line::Field("Piece", Data::Numbers(&piece)),
        Line::Field("Shape", Data::Bytes(game.piece.cells.as_flattened())),
    ];
    let field = game.cells[..usize::from(rows)].iter();
    let field = field.map(|row| Line::Field("Row", Data::Bytes(&row[..usize::from(columns)])));
    save_lines(files, GAME_FILE, Over::Itself, header(GAME[0].name, 1).into_iter().chain(lines).chain(field))
}

/// None when there is no game, or when what the file says is not one.
pub fn read_game(files: &mut dyn Files) -> Option<Game> {
    let mut start = Header::new(GAME);
    let mut read = Read {
        field: None,
        swaps: None,
        drunk: None,
        water: [None; MOST_WATER],
        piece: None,
        shape: None,
        cells: [[0; Field::MOST_COLUMNS]; Field::MOST_ROWS],
        rows: 0,
    };
    let result = read_lines::<256>(files, GAME_FILE, |part| {
        start.read(&part)?;
        read.line(&part)
    });
    if result.is_err() || start.missing().is_some() { None } else { read.finish() }
}

pub fn forget_game(files: &mut dyn Files) {
    // There may be none. One that stays is an old game to go on with, and nothing worse.
    _ = files.delete(GAME_FILE);
}

struct Read {
    field: Option<Field>,
    swaps: Option<u8>,
    drunk: Option<u8>,
    water: [Option<(u8, u8)>; MOST_WATER],
    piece: Option<[u8; 4]>,
    shape: Option<[[Cell; LARGEST]; LARGEST]>,
    cells: [[Cell; Field::MOST_COLUMNS]; Field::MOST_ROWS],
    rows: usize,
}

impl Read {
    fn line(&mut self, part: &Part<'_>) -> Result<(), Error> {
        let Some(field) = part.field else { return Ok(()) };
        let value = field.value;
        match field.key {
            "Size" => {
                let [columns, rows] = value.numbers().all()?;
                let field = [Field::Wide, Field::Tall].into_iter().find(|field| field.size() == (columns, rows));
                self.field = Some(field.ok_or(value.error(Wrong::Unknown))?);
            }
            "Swaps" => self.swaps = Some(value.numbers().one()?),
            "Drunk" => self.drunk = Some(value.numbers().one()?),
            "Water" => {
                let mut numbers = value.numbers();
                for place in &mut self.water {
                    let (Some(x), Some(y)) = (numbers.next().transpose()?, numbers.next().transpose()?) else { break };
                    *place = Some((x, y));
                }
            }
            "Piece" => self.piece = Some(value.numbers().all()?),
            "Shape" => {
                let cells: [u8; LARGEST * LARGEST] = value.bytes().all()?;
                let mut shape = [[0; LARGEST]; LARGEST];
                for (place, cell) in shape.as_flattened_mut().iter_mut().zip(cells) {
                    *place = cell & ANY;
                }
                self.shape = Some(shape);
            }
            "Row" => {
                let row = self.cells.get_mut(self.rows).ok_or(value.error(Wrong::TooMany))?;
                for (cell, byte) in row.iter_mut().zip(value.bytes()) {
                    *cell = byte? & ANY;
                }
                self.rows += 1;
            }
            _ => {}
        }
        Ok(())
    }

    /// Someone may have changed the file, so nothing in it may be outside of the field.
    fn finish(self) -> Option<Game> {
        let field = self.field?;
        let (columns, rows) = field.size();
        let [x, y, width, height] = self.piece?;
        let sizes = 1..=LARGEST as u8;
        let is_inside = sizes.contains(&width)
            && sizes.contains(&height)
            && x <= columns - width
            && y <= rows - height
            && self.water.iter().flatten().all(|(x, y)| *x < columns && *y < rows)
            && self.rows == usize::from(rows)
            && self.cells.iter().all(|row| row[usize::from(columns)..].iter().all(|cell| *cell == 0));
        let cells = self.shape?;
        let piece = Piece { x, y, width, height, cells };
        let is_piece = piece.cells().next().is_some();
        let (drunk, swaps) = (self.drunk?, self.swaps?);
        // More than four drinks are more than there was.
        (is_inside && is_piece && usize::from(drunk) <= MOST_WATER && swaps <= 9).then_some(Game {
            field,
            cells: self.cells,
            water: self.water,
            drunk,
            swaps,
            piece,
        })
    }
}
