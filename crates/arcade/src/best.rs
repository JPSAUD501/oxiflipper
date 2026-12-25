// SPDX-License-Identifier: GPL-3.0-only

//! The best of any game, in a file of its own.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "best.txt";
const KEY: &str = "Best";

/// Zero when there is none yet, or when what the file says is not one.
pub fn read(files: &mut dyn Files, kinds: &'static [Kind<()>]) -> Result<u16, Trouble> {
    let mut start = Header::new(kinds);
    let mut best = None;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        // A line that is there twice counts the first time, as in every file.
        if let (None, Some(field)) = (best, part.field.filter(|field| field.key == KEY)) {
            best = Some(field.value.beginning().trim().parse().unwrap_or(0));
        }
        Ok(())
    });
    match result {
        Ok(()) if start.missing().is_none() => Ok(best.unwrap_or(0)),
        Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(0),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Saves it when it is more than what the card has, and gives the one that is there then. The card is asked again,
/// because the one that was in when the app opened may be another one.
pub fn keep(files: &mut dyn Files, kinds: &'static [Kind<()>], score: u16) -> Result<u16, Trouble> {
    let best = read(files, kinds)?;
    if score <= best {
        return Ok(best);
    }
    let count = Line::Field(KEY, Data::Number(score.into()));
    save_lines(files, FILE, Over::Itself, header(kinds[0].name, 1).into_iter().chain([count]))?;
    Ok(score)
}
