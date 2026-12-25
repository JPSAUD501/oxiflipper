// SPDX-License-Identifier: GPL-3.0-only

//! The most full rows of any game, in a file of its own. Momentum's Heap Defence keeps nothing, so there is no format to
//! follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "best.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Heap Defence Best", versions: 1..=1, kind: () }];

/// Zero when there is none yet, or when what the file says is not one.
pub fn read(files: &mut dyn Files) -> Result<u16, Trouble> {
    let mut start = Header::new(KINDS);
    let mut best = 0;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Rows") {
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
pub fn keep(files: &mut dyn Files, rows: u16) -> Result<u16, Trouble> {
    let best = read(files)?;
    if rows <= best {
        return Ok(best);
    }
    let count = Line::Field("Rows", Data::Number(rows.into()));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([count]))?;
    Ok(rows)
}
