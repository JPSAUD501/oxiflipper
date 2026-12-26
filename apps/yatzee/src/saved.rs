// SPDX-License-Identifier: GPL-3.0-only

//! The game that is not over, and the best total. Momentum's app keeps nothing, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_table::Kept;

use crate::game::{BOXES, DICE, Game};

const BEST: &str = "best.txt";
const GAME: &str = "game.txt";
const BESTS: &[Kind<()>] = &[Kind { name: "Oxiflipper Yatzee Best", versions: 1..=1, kind: () }];
const GAMES: &[Kind<()>] = &[Kind { name: "Oxiflipper Yatzee Game", versions: 1..=1, kind: () }];

/// What is wrong in a file of ours is as if the file was not there. What is wrong with the card is not.
fn known<T>(result: Result<(), Fault>, value: T, none: T) -> Result<T, Trouble> {
    match result {
        Ok(()) => Ok(value),
        Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(none),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Zero when there is none yet.
pub fn best(files: &mut dyn Files) -> Result<u16, Trouble> {
    let mut start = Header::new(BESTS);
    let mut best = 0;
    let result = read_lines::<64>(files, BEST, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Points") {
            best = field.value.numbers().one()?;
        }
        Ok(())
    });
    known(result, if start.missing().is_none() { best } else { 0 }, 0)
}

/// Saves it when it is more than what the card has, and gives the one that is there then.
pub fn keep_best(files: &mut dyn Files, total: u16) -> Result<u16, Trouble> {
    let best = best(files)?;
    if total <= best {
        return Ok(best);
    }
    let points = Line::Field("Points", Data::Number(total.into()));
    save_lines(files, BEST, Over::Itself, header(BESTS[0].name, 1).into_iter().chain([points]))?;
    Ok(total)
}

impl Kept for Game {
    const NEW: Self = Self::NEW;

    fn read(files: &mut dyn Files) -> Result<Option<Self>, Trouble> {
        let mut start = Header::new(GAMES);
        let mut game = Self::NEW;
        // Each field once, and all of them.
        let mut fields = 0;
        let result = read_lines::<96>(files, GAME, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                "Dice" => game.dice = field.value.numbers().all()?,
                "Kept" => game.kept = field.value.switches().all()?,
                "Rolls" => game.rolls = field.value.numbers().one()?,
                "Boxes" => {
                    let boxes: [i32; BOXES] = field.value.numbers().all()?;
                    // One below zero is free, and one that is over 255 is nothing that a box can have.
                    game.boxes = boxes.map(|points| (points >= 0).then(|| u8::try_from(points).unwrap_or(u8::MAX)));
                }
                "Extra" => game.extra = field.value.numbers().one()?,
                _ => return Ok(()),
            }
            fields += 1;
            Ok(())
        });
        let is_whole = start.missing().is_none() && fields == 5 && game.is_right() && !game.is_over();
        known(result, is_whole.then_some(game), None)
    }

    fn write(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let dice: [u32; DICE] = self.dice.map(u32::from);
        let boxes = self.boxes.map(|points| points.map_or(-1, i32::from));
        let fields = [
            Line::Field("Dice", Data::Numbers(&dice)),
            Line::Field("Kept", Data::Items(&Switches(self.kept))),
            Line::Field("Rolls", Data::Number(self.rolls.into())),
            Line::Field("Boxes", Data::SignedNumbers(&boxes)),
            Line::Field("Extra", Data::Number(self.extra.into())),
        ];
        save_lines(files, GAME, Over::Itself, header(GAMES[0].name, 1).into_iter().chain(fields))
    }
}

struct Switches([bool; DICE]);

impl oxiflipper_files::Items for Switches {
    fn count(&self) -> usize {
        DICE
    }

    fn write(&self, at: usize, out: &mut dyn core::fmt::Write) -> core::fmt::Result {
        out.write_str(if self.0[at] { "true" } else { "false" })
    }
}
