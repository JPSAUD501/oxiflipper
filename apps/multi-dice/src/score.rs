// SPDX-License-Identifier: GPL-3.0-only

//! The draws of War that each player won. Momentum's app keeps nothing, so the file is ours and there is no format to
//! follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_table::Kept;

const FILE: &str = "score.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Multi-Dice Score", versions: 1..=1, kind: () }];

/// There is room for this beside a card. A held OK takes hours to get there.
pub const MOST: u32 = 99_999;

/// Of the player on the left, and of the one on the right.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Score(pub [u32; 2]);

impl Score {
    pub fn count(&mut self, player: usize) {
        self.0[player] = (self.0[player] + 1).min(MOST);
    }
}

impl Kept for Score {
    const NEW: Self = Self([0; 2]);

    fn read(files: &mut dyn Files) -> Result<Option<Self>, Trouble> {
        let mut start = Header::new(KINDS);
        let mut score = None;
        let result = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            if let Some(field) = part.field.filter(|field| field.key == "Won") {
                score = Some(Self(field.value.numbers().all()?));
            }
            Ok(())
        });
        match result {
            Ok(()) if start.missing().is_none() => Ok(score.filter(|Self(won)| won.iter().all(|won| *won <= MOST))),
            Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(None),
            Err(Fault::Card(trouble)) => Err(trouble),
        }
    }

    fn write(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let won = Line::Field("Won", Data::Numbers(&self.0));
        save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([won]))
    }
}
