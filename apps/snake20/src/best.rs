// SPDX-License-Identifier: GPL-3.0-only

//! The most fruits of any game, in a file of its own. Momentum's app keeps none, so there is no format to
//! follow. The game that goes on is in the saved game, and only comes here at its end.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "best.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Snake 2.0 Best", versions: 1..=1, kind: () }];

/// The game that goes on is not in it, so that it can still beat it at its end.
pub struct Best {
    /// Of the games before this one, as far as this app knows.
    before: u16,
    /// What the card has, as far as this app knows.
    kept: u16,
}

impl Best {
    /// With no card there is still a game. It is only said when there is something to keep.
    pub fn open(files: &mut dyn Files) -> Self {
        let kept = read(files).unwrap_or(0);
        Self { before: kept, kept }
    }

    pub fn with(&self, score: u16) -> u16 {
        self.before.max(score)
    }

    pub const fn is_beaten_by(&self, score: u16) -> bool {
        score > self.before
    }

    /// The game with this many is over for good, and the next one has it to beat.
    pub fn count(&mut self, score: u16) {
        self.before = self.with(score);
    }

    /// Saves what the card does not have yet. The card is asked again, because the one that was in when the app opened
    /// may be another one.
    pub fn keep(&mut self, files: &mut dyn Files, score: u16) -> Result<(), Trouble> {
        let most = self.with(score);
        if most <= self.kept {
            return Ok(());
        }
        let there = read(files)?;
        if there > self.kept {
            self.count(there);
        }
        if most > there {
            let count = Line::Field("Score", Data::Number(most.into()));
            save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([count]))?;
        }
        self.kept = most.max(there);
        Ok(())
    }
}

/// Zero when there is none yet, or when what the file says is not one.
fn read(files: &mut dyn Files) -> Result<u16, Trouble> {
    let mut start = Header::new(KINDS);
    let mut best = 0;
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == "Score") {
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
