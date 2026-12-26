// SPDX-License-Identifier: GPL-3.0-only

//! What a person left, for whoever closes the app before the cube is done. Momentum's app keeps nothing, so the file is
//! ours and there is no format to follow.

use oxiflipper_files::{Data, Error, Header, Kind, Line, Value, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_table::Kept;

use crate::scramble::{MOVES, Move, Scramble, written};

const FILE: &str = "scramble.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Cube Scramble", versions: 1..=1, kind: () }];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Left {
    pub scramble: Option<Scramble>,
    pub before: Option<Scramble>,
    pub vibrates: bool,
}

fn moves(value: Value<'_>) -> Result<Scramble, Error> {
    let words: [&str; MOVES] = value.words().all()?;
    let mut scramble = [Move { face: 'R', turn: "" }; MOVES];
    for (place, word) in scramble.iter_mut().zip(words) {
        *place = Move::read(word).map_err(|fault| value.error(fault))?;
    }
    Ok(scramble)
}

impl Kept for Left {
    const NEW: Self = Self { scramble: None, before: None, vibrates: false };

    fn read(files: &mut dyn Files) -> Result<Option<Self>, Trouble> {
        let mut start = Header::new(KINDS);
        let mut left = Self::NEW;
        let result = read_lines::<96>(files, FILE, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                "Scramble" => left.scramble = Some(moves(field.value)?),
                "Previous" => left.before = Some(moves(field.value)?),
                "Vibrate" => left.vibrates = field.value.switches().one()?,
                _ => {}
            }
            Ok(())
        });
        match result {
            Ok(()) if start.missing().is_none() => Ok(Some(left)),
            Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => Ok(None),
            Err(Fault::Card(trouble)) => Err(trouble),
        }
    }

    fn write(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let [scramble, before] = [&self.scramble, &self.before].map(|scramble| scramble.as_ref().map(written));
        let scramble = scramble.as_ref().map(|text| Line::Field("Scramble", Data::Text(text.as_str())));
        let before = before.as_ref().map(|text| Line::Field("Previous", Data::Text(text.as_str())));
        let vibrates = Line::Field("Vibrate", Data::Switch(self.vibrates));
        let lines = header(KINDS[0].name, 1).into_iter().chain([vibrates]).chain(scramble).chain(before);
        save_lines(files, FILE, Over::Itself, lines)
    }
}
