// SPDX-License-Identifier: GPL-3.0-only

//! The most rounds of any game, in a file of ours. Momentum's app writes all of its memory to a file at the end of a game
//! with a new best, and never reads it. What is in there still counts.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::game::ROUNDS;

const FILE: &str = "best.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Simon Says Best", versions: 1..=1, kind: () }];

const MOMENTUMS: &str = "game_simon_says.save";
/// How long it is, and where the best and the pace are in it. Both follow from how the compiler of the firmware puts the
/// app's memory together, with one byte for an enum, and were not seen in a file from a device.
const LENGTH: u32 = 1_052;
const BEST: u32 = 20;
const PACE: u32 = 28;

/// Zero when there is none yet, or when what the files say is not one.
pub fn read(files: &mut dyn Files) -> Result<u16, Trouble> {
    let mut start = Header::new(KINDS);
    let mut best = None;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let (None, Some(field)) = (best, part.field.filter(|field| field.key == "Rounds")) {
            best = Some(field.value.numbers::<u16>().one()?.min(ROUNDS));
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(best.unwrap_or(0)),
        Err(Fault::Card(Trouble::Gone)) => match read_momentums(files) {
            Err(Trouble::Gone) => Ok(0),
            result => result,
        },
        Ok(()) | Err(Fault::Content(_)) => Ok(0),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

fn read_momentums(files: &mut dyn Files) -> Result<u16, Trouble> {
    if files.size(MOMENTUMS)? != LENGTH {
        return Ok(0);
    }
    let mut number = |at: u32| {
        let mut bytes = [0; 4];
        let count = files.read(MOMENTUMS, at, &mut bytes)?;
        Ok(if count == bytes.len() { u32::from_le_bytes(bytes) } else { 0 })
    };
    // The pace never changes, so with another one these are not the places.
    let (pace, best) = (number(PACE)?, number(BEST)?);
    Ok(u16::try_from(best).ok().filter(|best| *best <= ROUNDS && pace == 500).unwrap_or(0))
}

/// Saves it when it is more than what the card has, and gives the one that is there then. The card is asked again,
/// because the one that was in when the app opened may be another one.
pub fn keep(files: &mut dyn Files, rounds: u16) -> Result<u16, Trouble> {
    let best = read(files)?;
    if rounds <= best {
        return Ok(best);
    }
    let count = Line::Field("Rounds", Data::Number(rounds.into()));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([count]))?;
    Ok(rounds)
}
