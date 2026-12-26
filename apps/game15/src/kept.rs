// SPDX-License-Identifier: GPL-3.0-only

//! The file of Momentum's app, which has one game and the best of all. It is 28 bytes, with the low byte first:
//!
//! | Bytes | What |
//! | --- | --- |
//! | 0 and 1 | The fewest moves of any game that was solved, or 0 |
//! | 2 | 0 for a game to go on with, and 1 for one that is solved |
//! | 4 and 5 | The moves |
//! | 8 to 11 | The time, in steps of 50 ms |
//! | 12 to 27 | The tiles, as [`Board`] has them |
//!
//! The others say nothing.

use oxiflipper_kit::{Files, Over, Trouble};

use crate::game::{Board, Game};

const FILE: &str = "game15.save";
const LENGTH: usize = 28;
const PLAYING: u8 = 0;
const SOLVED: u8 = 1;

pub struct Kept {
    pub best: Option<u16>,
    pub game: Last,
}

/// The game that the file has.
pub enum Last {
    ToGoOn(Game),
    /// There is none, or it was solved.
    Over,
    /// The file is too short, or has tiles that no game has.
    Damaged,
}

pub fn read(files: &mut dyn Files) -> Result<Kept, Trouble> {
    let mut bytes = [0; LENGTH];
    let mut length = 0;
    while length < LENGTH {
        match files.read(FILE, length as u32, &mut bytes[length..]) {
            Ok(0) => break,
            Ok(count) => length += count,
            Err(Trouble::Gone) => return Ok(Kept { best: None, game: Last::Over }),
            Err(trouble) => return Err(trouble),
        }
    }
    let two = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let time = u32::from(two(8)) | u32::from(two(10)) << 16;
    let tiles = core::array::from_fn(|at| bytes[12 + at]);
    let game = match Board::new(tiles) {
        _ if length < LENGTH => Last::Damaged,
        _ if bytes[2] != PLAYING => Last::Over,
        // Momentum's app writes this at a new best, before it says that the game is solved.
        Some(board) if board.is_solved() => Last::Over,
        Some(board) => Last::ToGoOn(Game::new(board, two(4), time)),
        None => Last::Damaged,
    };
    // A part of a file has its best too.
    Ok(Kept { best: Some(two(0)).filter(|best| *best > 0), game })
}

pub fn save(files: &mut dyn Files, best: Option<u16>, game: &Game) -> Result<(), Trouble> {
    let mut bytes = [0; LENGTH];
    bytes[..2].copy_from_slice(&best.unwrap_or(0).to_le_bytes());
    bytes[2] = if game.board.is_solved() { SOLVED } else { PLAYING };
    bytes[4..6].copy_from_slice(&game.moves.to_le_bytes());
    bytes[8..12].copy_from_slice(&game.time.to_le_bytes());
    bytes[12..].copy_from_slice(game.board.tiles());
    let mut rest = bytes.as_slice();
    files.save(FILE, Over::Itself, &mut |piece| {
        let count = rest.len().min(piece.len());
        let (now, later) = rest.split_at(count);
        piece[..count].copy_from_slice(now);
        rest = later;
        count
    })
}
