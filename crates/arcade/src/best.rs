// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

/// Where the best of a game is, in the folder of the app.
#[derive(Clone, Copy)]
pub enum Best {
    /// Momentum's app keeps none, so it goes in a file of ours. It has one kind and one version.
    Ours(&'static [Kind<()>]),
    /// The file of Momentum's app with this name, which is one whole number of four bytes, the lowest first. It is as
    /// C has it in memory, so there is nothing around it.
    Number(&'static str),
}

const FILE: &str = "best.txt";
const KEY: &str = "Best";

impl Best {
    /// Zero when there is none yet, or when what the file says is not one.
    pub(crate) fn read(self, files: &mut dyn Files) -> Result<u32, Trouble> {
        let result = match self {
            Self::Ours(kinds) => read_text(files, kinds),
            Self::Number(file) => read_number(files, file),
        };
        if result == Err(Trouble::Gone) { Ok(0) } else { result }
    }

    /// Saves it when it is more than what the card has, and gives the one that is there then. The card is asked again,
    /// because the one that was in when the app opened may be another one.
    pub(crate) fn keep(self, files: &mut dyn Files, score: u32) -> Result<u32, Trouble> {
        let best = self.read(files)?;
        if score <= best {
            return Ok(best);
        }
        match self {
            Self::Ours(kinds) => {
                let count = Line::Field(KEY, Data::Number(score));
                save_lines(files, FILE, Over::Itself, header(kinds[0].name, 1).into_iter().chain([count]))?;
            }
            Self::Number(file) => {
                let bytes = i32::try_from(score).unwrap_or(i32::MAX).to_le_bytes();
                let mut rest = bytes.as_slice();
                files.save(file, Over::Itself, &mut |piece| {
                    let (now, later) = rest.split_at(rest.len().min(piece.len()));
                    piece[..now.len()].copy_from_slice(now);
                    rest = later;
                    now.len()
                })?;
            }
        }
        Ok(score)
    }
}

fn read_text(files: &mut dyn Files, kinds: &'static [Kind<()>]) -> Result<u32, Trouble> {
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
        Ok(()) | Err(Fault::Content(_)) => Ok(0),
        Err(Fault::Card(trouble)) => Err(trouble),
    }
}

/// Of a file that is too short, what is missing is zero, as in Momentum.
fn read_number(files: &mut dyn Files, file: &str) -> Result<u32, Trouble> {
    let mut bytes = [0; 4];
    let mut filled = 0;
    while filled < bytes.len() {
        match files.read(file, filled as u32, &mut bytes[filled..])? {
            0 => break,
            count => filled += count,
        }
    }
    Ok(i32::from_le_bytes(bytes).max(0).unsigned_abs())
}
