// SPDX-License-Identifier: GPL-3.0-only

//! The game that goes on another day, and the best time for each level. Momentum's app keeps nothing, so there is no
//! format to follow.

use oxiflipper_files::{Data, Error, Fault as Wrong, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::{
    level::{LEVELS, MOST_CELLS, MOST_FOES},
    math::{Few, ONE, Point},
    world::{FOE_HEALTH, HEALTHY, Mood, World},
};

const GAME: &str = "game.txt";
const BEST: &str = "best.txt";
const GAMES: &[Kind<()>] = &[Kind { name: "Oxiflipper DOOM Game", versions: 1..=1, kind: () }];
const BESTS: &[Kind<()>] = &[Kind { name: "Oxiflipper DOOM Best", versions: 1..=1, kind: () }];

/// In seconds. Zero is that nobody got out of that level yet.
pub type Best = [u32; LEVELS.len()];

/// What the lines say, until all of them are there. The foes, and the rows of what was seen, come in the order of the
/// level.
#[derive(Default)]
struct Told {
    level: Option<usize>,
    /// In parts of a cell and of a turn: x, y and where they look.
    person: Option<[i32; 3]>,
    health: Option<u8>,
    keys: u8,
    /// In steps, of this level and of the whole game.
    time: [u32; 2],
    /// x, y, health, and whether it minds the person.
    foes: Few<[i32; 4], MOST_FOES>,
    /// A bit for each one that is taken or open.
    items: u32,
    doors: u32,
    seen: Few<u32, MOST_CELLS>,
}

/// The game and the steps of all of it. None is that there is none, or that somebody wrote in the file what cannot be.
pub fn read_game(files: &mut dyn Files) -> Option<(World, u32)> {
    let mut start = Header::new(GAMES);
    let mut told = Told::default();
    read_lines::<96>(files, GAME, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        let value = field.value;
        match field.key {
            "Level" => told.level = Some(value.numbers().one()?),
            "Person" => told.person = Some(value.numbers().all()?),
            "Health" => told.health = Some(value.numbers().one()?),
            "Keys" => told.keys = value.numbers().one()?,
            "Time" => told.time = value.numbers().all()?,
            "Foe" => told.foes.push(value.numbers().all()?),
            "Items" => told.items = value.numbers().one()?,
            "Doors" => told.doors = value.numbers().one()?,
            "Seen" => told.seen.push(value.numbers().one()?),
            _ => {}
        }
        Ok(())
    })
    .ok()?;
    if start.missing().is_some() { None } else { told.world() }
}

impl Told {
    fn world(&self) -> Option<(World, u32)> {
        let number = self.level?.checked_sub(1).filter(|number| *number < LEVELS.len())?;
        let mut world = World::new(number, self.health.filter(|health| (1..=HEALTHY).contains(health))?);
        for (at, item) in world.items.iter_mut().enumerate() {
            item.is_taken = self.items & 1 << at != 0;
        }
        for (at, door) in world.doors.iter_mut().enumerate() {
            door.open = if self.doors & 1 << at != 0 { ONE } else { 0 };
        }
        world.keys = self.keys.min(world.items.iter().filter(|item| item.is_key && item.is_taken).count() as u8);
        let [x, y, looks] = self.person?;
        let inside = 0..MOST_CELLS as i32 * ONE;
        let place = |world: &World, x, y| {
            let is_inside = inside.contains(&x) && inside.contains(&y);
            Some(Point::new(x, y)).filter(|at| is_inside && world.has_room(*at))
        };
        (world.at, world.looks) = (place(&world, x, y)?, looks as u16);
        // One that the file does not tell of is where the level has it at first.
        for at in 0..self.foes.len().min(world.foes.len()) {
            let [x, y, health, is_known] = self.foes[at];
            let (place, health) = (place(&world, x, y)?, u8::try_from(health).ok()?.min(FOE_HEALTH));
            let foe = &mut world.foes[at];
            (foe.at, foe.health, foe.is_known) = (place, health, is_known != 0);
            foe.mood = if health == 0 { Mood::Dead } else { Mood::Stands };
        }
        for (row, seen) in world.seen.iter_mut().zip(self.seen.iter()) {
            *row |= seen;
        }
        world.steps = self.time[0];
        Some((world, self.time[1]))
    }
}

/// `steps` are those of the whole game.
pub fn keep_game(files: &mut dyn Files, world: &World, steps: u32) -> Result<(), Trouble> {
    let bits = |all: &mut dyn Iterator<Item = bool>| {
        all.enumerate().fold(0, |bits, (at, is_so)| bits | u32::from(is_so) << at)
    };
    let person = [world.at.x, world.at.y, world.looks.into()];
    let time = [world.steps, steps];
    let mut foes = Few::<[i32; 4], MOST_FOES>::default();
    for foe in world.foes.iter() {
        foes.push([foe.at.x, foe.at.y, foe.health.into(), foe.is_known.into()]);
    }
    let start = header(GAMES[0].name, 1).into_iter();
    let lines = [
        Line::Field("Level", Data::Number(world.number as u32 + 1)),
        Line::Field("Person", Data::SignedNumbers(&person)),
        Line::Field("Health", Data::Number(world.health.into())),
        Line::Field("Keys", Data::Number(world.keys.into())),
        Line::Field("Time", Data::Numbers(&time)),
        Line::Field("Items", Data::Number(bits(&mut world.items.iter().map(|item| item.is_taken)))),
        // One that is on its way is open next time.
        Line::Field("Doors", Data::Number(bits(&mut world.doors.iter().map(|door| door.open > 0)))),
    ];
    let foes = foes.iter().map(|foe| Line::Field("Foe", Data::SignedNumbers(foe)));
    let seen = world.seen.iter().map(|row| Line::Field("Seen", Data::Number(*row)));
    save_lines(files, GAME, Over::Itself, start.chain(lines).chain(foes).chain(seen))
}

/// Whoever got out of the last level has nothing to go on with.
pub fn drop_game(files: &mut dyn Files) -> Result<(), Trouble> {
    match files.delete(GAME) {
        Err(Trouble::Gone) => Ok(()),
        result => result,
    }
}

pub fn read_best(files: &mut dyn Files) -> Result<Best, Trouble> {
    let mut start = Header::new(BESTS);
    let mut best = Best::default();
    let result = read_lines::<96>(files, BEST, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Times") {
            best = field.value.numbers().all()?;
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(best),
        Ok(()) | Err(Fault::Content(Error { fault: Wrong::OtherKind | Wrong::Missing(_), .. })) => Ok(Best::default()),
        Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(Best::default()),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Keeps the better of these and of those on the card, which may be another one by now, and gives them.
pub fn keep_best(files: &mut dyn Files, best: Best) -> Result<Best, Trouble> {
    let before = read_best(files)?;
    let mut best = best;
    for (now, before) in best.iter_mut().zip(before) {
        *now = [*now, before].into_iter().filter(|time| *time > 0).min().unwrap_or(0);
    }
    if best != before {
        let times = Line::Field("Times", Data::Numbers(&best));
        save_lines(files, BEST, Over::Itself, header(BESTS[0].name, 1).into_iter().chain([times]))?;
    }
    Ok(best)
}
