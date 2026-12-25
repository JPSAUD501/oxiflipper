// SPDX-License-Identifier: GPL-3.0-only

//! The settings are in the file of Momentum's app. It keeps neither the best times, nor whether a field needs no guess,
//! nor a game that is not over, so those are in files of ours.

use oxiflipper_files::{Data, Error, Field as Entry, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::{
    field::{Field, Plan},
    tiles::{At, MOST, Size, Tiles},
};

const SETTINGS: &str = "mine_sweeper_redux.conf";
const GUESSES: &str = "no_guess.txt";
const TIMES: &str = "best.txt";
const GAME: &str = "game.txt";

/// Momentum's app does not read the versions before it, and one that comes after has the same lines.
const VERSION: u32 = 2;
const SETTINGS_KINDS: &[Kind<()>] =
    &[Kind { name: "Mine Sweeper Redux Config File", versions: VERSION..=u32::MAX, kind: () }];
const GUESSES_KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Mine Sweeper Guesses", versions: 1..=1, kind: () }];
const TIMES_KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Mine Sweeper Times", versions: 1..=1, kind: () }];
const GAME_KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Mine Sweeper Game", versions: 1..=1, kind: () }];

pub const LEAST_WIDTH: u8 = 16;
pub const LEAST_HEIGHT: u8 = 7;
pub const MOST_SIDE: u8 = MOST as u8;
pub const HARDEST: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub plan: Plan,
    /// Sounds and vibration.
    pub has_effects: bool,
    /// The fields can be solved with no guess.
    pub no_guess: bool,
}

impl Settings {
    pub const FIRST: Self =
        Self { plan: Plan { size: Size { width: 16, height: 7 }, difficulty: 0 }, has_effects: true, no_guess: true };
}

/// The fastest win with a plan.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Time {
    pub plan: Plan,
    pub no_guess: bool,
    pub seconds: u32,
}

/// The fastest of the plans that were won last.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Times([Option<Time>; 8]);

impl Times {
    pub fn of(&self, plan: Plan, no_guess: bool) -> Option<u32> {
        let time = self.0.iter().flatten().find(|time| time.plan == plan && time.no_guess == no_guess);
        time.map(|time| time.seconds)
    }

    /// Keeps it when there is no faster one, and says whether it did. The one that was there longest makes room.
    pub fn keep(&mut self, time: Time) -> bool {
        if self.of(time.plan, time.no_guess).is_some_and(|seconds| seconds <= time.seconds) {
            return false;
        }
        let is_other = |other: &Time| other.plan != time.plan || other.no_guess != time.no_guess;
        let mut others = self.clone().0.into_iter().flatten().filter(is_other);
        self.0 = core::array::from_fn(|at| if at == 0 { Some(time) } else { others.next() });
        true
    }
}

/// A game that is not over.
pub struct Game {
    pub field: Field,
    pub at: At,
    pub no_guess: bool,
    pub seconds: u32,
}

/// Reads a file that has nothing that a person wrote. False is that it is not there or makes no sense, and then what
/// was read from it is no use.
fn read<const ROOM: usize>(
    files: &mut dyn Files,
    file: &str,
    kinds: &'static [Kind<()>],
    mut each: impl FnMut(Entry<'_>) -> Result<(), Error>,
) -> Result<bool, Trouble> {
    let mut start = Header::new(kinds);
    let result = read_lines::<ROOM>(files, file, |part| {
        let is_in_header = start.missing().is_some();
        start.read(&part)?;
        part.field.filter(|_| !is_in_header).map_or(Ok(()), &mut each)
    });
    match result {
        Ok(()) => Ok(start.missing().is_none()),
        Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(false),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

pub fn read_settings(files: &mut dyn Files) -> Result<Settings, Trouble> {
    // What Momentum's app takes for a line that is missing.
    let (mut width, mut height, mut difficulty, mut effects) = (None, None, None, None);
    let is_whole = read::<64>(files, SETTINGS, SETTINGS_KINDS, |entry| {
        let place = match entry.key {
            "BoardWidth" => &mut width,
            "BoardHeight" => &mut height,
            "BoardDifficulty" => &mut difficulty,
            "FeedbackEnabled" => &mut effects,
            _ => return Ok(()),
        };
        // A line that is there twice counts the first time.
        if place.is_none() {
            *place = Some(entry.value.numbers::<u32>().one()?);
        }
        Ok(())
    })?;
    let mut settings = Settings::FIRST;
    if is_whole {
        let side = |given: Option<u32>, least: u8| {
            given.unwrap_or(LEAST_WIDTH.into()).clamp(least.into(), MOST_SIDE.into()) as u8
        };
        let size = Size { width: side(width, LEAST_WIDTH), height: side(height, LEAST_HEIGHT) };
        let difficulty = difficulty.unwrap_or(0).min(HARDEST.into()) as u8;
        settings.plan = Plan { size, difficulty };
        settings.has_effects = effects != Some(0);
    }
    read::<64>(files, GUESSES, GUESSES_KINDS, |entry| {
        if entry.key == "No guess" {
            settings.no_guess = entry.value.switches().one()?;
        }
        Ok(())
    })?;
    Ok(settings)
}

pub fn save_settings(files: &mut dyn Files, settings: Settings) -> Result<(), Trouble> {
    let Plan { size, difficulty } = settings.plan;
    let lines = [
        Line::Field("BoardWidth", Data::Number(size.width.into())),
        Line::Field("BoardHeight", Data::Number(size.height.into())),
        Line::Field("BoardDifficulty", Data::Number(difficulty.into())),
        Line::Field("FeedbackEnabled", Data::Number(settings.has_effects.into())),
    ];
    let start = header(SETTINGS_KINDS[0].name, VERSION);
    save_lines(files, SETTINGS, Over::Itself, start.into_iter().chain(lines))?;
    let line = Line::Field("No guess", Data::Switch(settings.no_guess));
    save_lines(files, GUESSES, Over::Itself, header(GUESSES_KINDS[0].name, 1).into_iter().chain([line]))
}

/// The size, the difficulty, whether it needs no guess, and the seconds.
type Row = [u32; 5];

const fn row(Time { plan: Plan { size, difficulty }, no_guess, seconds }: Time) -> Row {
    [size.width as u32, size.height as u32, difficulty as u32, no_guess as u32, seconds]
}

fn plan(width: u32, height: u32, difficulty: u32) -> Option<Plan> {
    let side = |given: u32, least: u8| u8::try_from(given).ok().filter(|side| (least..=MOST_SIDE).contains(side));
    let size = Size { width: side(width, LEAST_WIDTH)?, height: side(height, LEAST_HEIGHT)? };
    let difficulty = u8::try_from(difficulty).ok().filter(|difficulty| *difficulty <= HARDEST)?;
    Some(Plan { size, difficulty })
}

pub fn read_times(files: &mut dyn Files) -> Result<Times, Trouble> {
    let mut times = Times::default();
    let mut count = 0;
    let is_whole = read::<64>(files, TIMES, TIMES_KINDS, |entry| {
        if entry.key == "Time" && count < times.0.len() {
            let [width, height, difficulty, no_guess, seconds] = entry.value.numbers().all()?;
            times.0[count] =
                plan(width, height, difficulty).map(|plan| Time { plan, no_guess: no_guess != 0, seconds });
            count += 1;
        }
        Ok(())
    })?;
    Ok(if is_whole { times } else { Times::default() })
}

/// Puts these together with those on the card, which may be another one than when the app opened.
pub fn keep_times(files: &mut dyn Files, times: &mut Times) -> Result<(), Trouble> {
    let mut all = read_times(files)?;
    for time in times.0.iter().rev().flatten() {
        all.keep(*time);
    }
    *times = all;
    let rows = times.0.map(|time| time.map(row));
    let lines = rows.iter().flatten().map(|row| Line::Field("Time", Data::Numbers(row)));
    save_lines(files, TIMES, Over::Itself, header(TIMES_KINDS[0].name, 1).into_iter().chain(lines))
}

/// None is that there is none, or none that can go on.
pub fn read_game(files: &mut dyn Files) -> Result<Option<Game>, Trouble> {
    let mut about = None;
    let mut at = At::default();
    let mut tiles = [None; 3];
    // A row of tiles for each number, which has up to ten digits.
    let is_whole = read::<384>(files, GAME, GAME_KINDS, |entry| {
        let which = match entry.key {
            "Game" => {
                let [width, height, difficulty, no_guess, seconds] = entry.value.numbers().all()?;
                about = plan(width, height, difficulty).map(|plan| (plan, no_guess != 0, seconds));
                return Ok(());
            }
            "At" => {
                let [x, y] = entry.value.numbers().all()?;
                at = At { x, y };
                return Ok(());
            }
            "Mines" => 0,
            "Open" => 1,
            "Flags" => 2,
            _ => return Ok(()),
        };
        tiles[which] = Some(Tiles(entry.value.numbers().all()?));
        Ok(())
    })?;
    let (Some((plan, no_guess, seconds)), [Some(mines), Some(open), Some(flags)], true) = (about, tiles, is_whole)
    else {
        return Ok(None);
    };
    let field = Field { plan, mines, open, flags };
    let is_inside = ((mines | open | flags) & !plan.size.all()).is_empty()
        && at.x < plan.size.width
        && at.y < plan.size.height
        && (open & flags).is_empty()
        && mines.count() == plan.mines()
        && flags.count() <= plan.mines();
    Ok((is_inside && field.has_begun() && !field.is_over()).then_some(Game { field, at, no_guess, seconds }))
}

pub fn save_game(files: &mut dyn Files, game: &Game) -> Result<(), Trouble> {
    let Game { field: Field { plan, mines, open, flags }, at, no_guess, seconds } = game;
    let about = row(Time { plan: *plan, no_guess: *no_guess, seconds: *seconds });
    let at = [at.x.into(), at.y.into()];
    let lines = [
        Line::Field("Game", Data::Numbers(&about)),
        Line::Field("At", Data::Numbers(&at)),
        Line::Field("Mines", Data::Numbers(&mines.0)),
        Line::Field("Open", Data::Numbers(&open.0)),
        Line::Field("Flags", Data::Numbers(&flags.0)),
    ];
    save_lines(files, GAME, Over::Itself, header(GAME_KINDS[0].name, 1).into_iter().chain(lines))
}

/// The game is over, so it cannot go on.
pub fn forget_game(files: &mut dyn Files) -> Result<(), Trouble> {
    match files.delete(GAME) {
        Err(Trouble::Gone) => Ok(()),
        result => result,
    }
}
