// SPDX-License-Identifier: GPL-3.0-only

//! The saved game, byte by byte as Momentum's app has it, so that it goes on in either firmware. It has no name, no
//! version and no sum, so what is in it is looked at before it is used.

use oxiflipper_kit::{Files, Over, Trouble};

use crate::game::{CELLS, Cell, Game, LONGEST, SHORTEST, State, Way};

const FILE: &str = "snake2.save";
const SIZE: usize = 952;
/// Where each part begins. What is between them means nothing.
const BODY: usize = 4;
const LENGTH: usize = BODY + 2 * CELLS;
const GOES: usize = LENGTH + 2;
const WANTS: usize = GOES + 1;
const FRUIT: usize = WANTS + 1;
const STATE: usize = FRUIT + 2;
const ENDLESS: usize = STATE + 1;
const SECONDS: usize = 948;

/// The numbers that the file has for them.
const PLAYS: u8 = 0;
const PAUSED: u8 = 1;
const BLOCKED: u8 = 2;
const OVER: u8 = 3;

pub struct Saved {
    pub game: Game,
    pub seconds: u32,
}

/// What tells a saved game from another one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    length: usize,
    head: Cell,
    fruit: Cell,
    seconds: u32,
}

impl Mark {
    fn of(game: &Game, seconds: u32) -> Self {
        Self { length: game.length, head: game.cells[0], fruit: game.fruit, seconds }
    }
}

impl Saved {
    pub fn mark(&self) -> Mark {
        Mark::of(&self.game, self.seconds)
    }

    pub fn is_over(&self) -> bool {
        self.game.state == State::Over
    }
}

/// None when there is no game in it. The endless mode is kept from a file that has it, as there. A card that does not
/// say what is on it is no card without a game.
pub fn read(files: &mut dyn Files) -> Result<(Option<Saved>, bool), Trouble> {
    let mut bytes = [0; SIZE];
    let mut count = 0;
    while count < SIZE {
        match files.read(FILE, count as u32, &mut bytes[count..]) {
            Ok(0) | Err(Trouble::Gone) => break,
            Ok(more) => count += more,
            Err(trouble) => return Err(trouble),
        }
    }
    let saved = if count == SIZE { parse(&bytes) } else { None };
    Ok((saved, count > ENDLESS && bytes[ENDLESS] == 1))
}

/// The game on the card that can go on, if there is one.
pub fn mark(files: &mut dyn Files) -> Result<Option<Mark>, Trouble> {
    let (saved, _) = read(files)?;
    Ok(saved.filter(|saved| !saved.is_over()).map(|saved| saved.mark()))
}

pub fn parse(bytes: &[u8; SIZE]) -> Option<Saved> {
    let way = |at: usize| Way::ALL.get(usize::from(bytes[at])).copied();
    let cell = |at: usize| Some(Cell::new(bytes[at], bytes[at + 1])).filter(|cell| cell.is_inside());
    let length = usize::from(u16::from_le_bytes([bytes[LENGTH], bytes[LENGTH + 1]]));
    if !(SHORTEST..=LONGEST).contains(&length) {
        return None;
    }
    let mut game = Game::new(bytes[ENDLESS] == 1);
    for (at, place) in game.cells[..length].iter_mut().enumerate() {
        *place = cell(BODY + 2 * at)?;
    }
    (game.length, game.goes, game.fruit) = (length, way(GOES)?, cell(FRUIT)?);
    game.want(way(WANTS)?);
    game.state = match bytes[STATE] {
        _ if length == LONGEST => State::Over,
        PLAYS | PAUSED => State::Plays,
        BLOCKED => State::Blocked,
        OVER => State::Over,
        _ => return None,
    };
    let seconds = u32::from_le_bytes(bytes[SECONDS..].try_into().ok()?);
    Some(Saved { game, seconds })
}

pub fn write(game: &Game, seconds: u32) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    for (cell, pair) in game.body().iter().zip(bytes[BODY..].as_chunks_mut::<2>().0) {
        *pair = [cell.column, cell.row];
    }
    bytes[LENGTH..GOES].copy_from_slice(&(game.length as u16).to_le_bytes());
    bytes[GOES] = game.goes as u8;
    bytes[WANTS] = game.wants() as u8;
    bytes[FRUIT..STATE].copy_from_slice(&[game.fruit.column, game.fruit.row]);
    bytes[STATE] = match game.state {
        State::Plays => PAUSED,
        State::Blocked => BLOCKED,
        State::Over => OVER,
    };
    bytes[ENDLESS] = u8::from(game.is_endless);
    bytes[SECONDS..].copy_from_slice(&seconds.to_le_bytes());
    bytes
}

/// Takes the place of a game that is over, and of the one that is `known`. Any other is [`Trouble::Taken`]: the card did
/// not say before that it has one, or is not the same card any more.
pub fn save(files: &mut dyn Files, game: &Game, seconds: u32, known: Option<Mark>) -> Result<Mark, Trouble> {
    if mark(files)?.is_some_and(|there| Some(there) != known) {
        return Err(Trouble::Taken);
    }
    let bytes = write(game, seconds);
    let mut left = &bytes[..];
    files.save(FILE, Over::Itself, &mut |piece| {
        let (now, later) = left.split_at(left.len().min(piece.len()));
        piece[..now.len()].copy_from_slice(now);
        left = later;
        now.len()
    })?;
    Ok(Mark::of(game, seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Momentum's app wrote opens as the same game, and what ours writes of it is the same but for what the app
    /// does not read.
    #[test]
    fn a_game_from_momentum_goes_there_and_back() {
        let golden = oxiflipper_golden::open("apps/snake");
        let files: Vec<_> = golden.cases().iter().filter(|case| case.find("file").is_some()).collect();
        assert!(!files.is_empty());
        for case in files {
            let bytes: [u8; SIZE] = case.hex("file").try_into().expect("952 bytes");
            let Saved { game, seconds } = parse(&bytes).expect("a game");
            let cell = |cell: &Cell| format!("{},{}", cell.column, cell.row);
            let body: Vec<_> = game.body().iter().map(cell).collect();
            assert_eq!(body.join(" "), case.get("body"), "{}", case.name());
            assert_eq!(cell(&game.fruit), case.get("fruit"), "{}", case.name());
            assert_eq!(game.score().to_string(), case.get("score"), "{}", case.name());
            assert_eq!(seconds.to_string(), case.get("seconds"), "{}", case.name());
            assert_eq!(u8::from(game.is_endless).to_string(), case.get("endless"), "{}", case.name());
            let state = match case.get("state") {
                "plays" | "paused" => State::Plays,
                "blocked" => State::Blocked,
                _ => State::Over,
            };
            assert_eq!(game.state, state, "{}", case.name());

            let ours = write(&game, seconds);
            let is_read = |at: usize| (BODY..BODY + 2 * game.length).contains(&at) || (LENGTH..STATE).contains(&at);
            for at in (0..SIZE).filter(|at| is_read(*at) || *at == ENDLESS || *at >= SECONDS) {
                assert_eq!(ours[at], bytes[at], "{}, byte {at}", case.name());
            }
        }
    }
}
