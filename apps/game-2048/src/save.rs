// SPDX-License-Identifier: GPL-3.0-only

//! The game that goes on and the best one, in the file of Momentum's app. It is the memory of its game as it was, so
//! some of the bytes say nothing here.

use oxiflipper_kit::{Files, Over, Trouble};

use crate::game::{Game, MOST, PLACES};

const FILE: &str = "game_2048.save";
const SIZE: usize = 40;

/// Where each thing is. All numbers begin with the lowest byte.
const STATE: usize = 4;
const TILES: usize = 5;
const SCORE: usize = 24;
const MOVES: usize = 28;
const BEST: usize = 36;

/// Momentum's game waits for a key that moves the tiles. Before it is an open menu, and after it the end.
const GOES_ON: u8 = 1;
const ENDED: u8 = 2;

/// None when there is no game, or none that makes sense.
pub fn read(files: &mut dyn Files) -> Option<Game> {
    let mut bytes = [0; SIZE];
    match files.read(FILE, 0, &mut bytes) {
        Ok(SIZE) => from_bytes(&bytes),
        _ => None,
    }
}

pub fn write(files: &mut dyn Files, game: &Game) -> Result<(), Trouble> {
    let bytes = to_bytes(game);
    let mut rest = &bytes[..];
    files.save(FILE, Over::Itself, &mut |piece| {
        let (now, later) = rest.split_at(piece.len().min(rest.len()));
        piece[..now.len()].copy_from_slice(now);
        rest = later;
        now.len()
    })
}

fn from_bytes(bytes: &[u8; SIZE]) -> Option<Game> {
    let number = |at: usize| Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let tiles = *bytes.get(TILES..)?.first_chunk::<PLACES>()?;
    let is_game = bytes[STATE] <= ENDED && tiles.iter().all(|tile| *tile <= MOST) && tiles != [0; PLACES];
    let (score, best) = (number(SCORE)?, number(BEST)?);
    // Momentum's only counts a game as the best one when it is over.
    is_game.then_some(Game { tiles, score, moves: number(MOVES)?, best: best.max(score) })
}

fn to_bytes(game: &Game) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    bytes[STATE] = GOES_ON;
    bytes[TILES..TILES + PLACES].copy_from_slice(&game.tiles);
    for (at, number) in [(SCORE, game.score), (MOVES, game.moves), (BEST, game.best)] {
        bytes[at..at + 4].copy_from_slice(&number.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_momentum_is_read_and_written_as_it_is() {
        let golden = oxiflipper_golden::open("apps/2048");
        let case = golden.cases().iter().find(|case| case.name() == "file").expect("the file");
        let file: [u8; SIZE] = case.hex("bytes").try_into().expect("a file of this size");
        let game = from_bytes(&file).expect("a game");
        assert_eq!(game.tiles.map(|tile| format!("{tile:x}")).concat(), case.get("board"));
        for (ours, name) in [(game.score, "score"), (game.moves, "moves"), (game.best, "best")] {
            assert_eq!(ours.to_string(), case.get(name));
        }
        assert_eq!(to_bytes(&game), file);
    }
}
