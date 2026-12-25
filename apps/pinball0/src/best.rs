// SPDX-License-Identifier: GPL-3.0-only

//! The most points on each table, in a file of its own for each. Momentum's app keeps none, so there is no format to
//! follow.

use oxiflipper_design::Line as Name;
use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Pinball0 Best", versions: 1..=1, kind: () }];

/// Zero when there is none yet, or when what the file says is not one.
pub fn read(files: &mut dyn Files, file: &Name) -> Result<u32, Trouble> {
    let mut start = Header::new(KINDS);
    let mut best = 0;
    let result = read_lines::<64>(files, file.as_str(), |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Points") {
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
/// because the one that was in when the game began may be another one.
pub fn keep(files: &mut dyn Files, file: &Name, points: u32) -> Result<u32, Trouble> {
    let best = read(files, file)?;
    if points <= best {
        return Ok(best);
    }
    let count = Line::Field("Points", Data::Number(points.into()));
    save_lines(files, file.as_str(), Over::Itself, header(KINDS[0].name, 1).into_iter().chain([count]))?;
    Ok(points)
}
