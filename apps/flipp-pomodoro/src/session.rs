// SPDX-License-Identifier: GPL-3.0-only

//! Where the person is in the cycle and how many blocks they finished today, in a file of its own. Momentum's app
//! forgets both as it closes, so there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

use crate::stage::Stage;

const FILE: &str = "session.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Pomodoro", versions: 1..=1, kind: () }];

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Session {
    /// Since 1970.
    pub day: u32,
    /// Blocks of focus of that day.
    pub finished: u32,
    pub stage: Stage,
    /// How long this stage is, which may be another time than the next one like it has.
    pub minutes: u8,
    /// How many seconds of it are over.
    pub gone: u32,
}

/// None is that there is none, or none that makes sense: then the day begins with the first block.
pub fn read(files: &mut dyn Files) -> Option<Session> {
    let mut start = Header::new(KINDS);
    let mut session = Session::default();
    let result = read_lines::<64>(files, FILE, |part| {
        start.read(&part)?;
        if let Some(field) = part.field {
            let number = field.value.beginning().trim().parse().unwrap_or(0);
            match field.key {
                "Day" => session.day = number,
                "Finished" => session.finished = number,
                "Stage" => session.stage = Stage::new(number as u8),
                "Minutes" => session.minutes = u8::try_from(number).unwrap_or(0),
                "Gone" => session.gone = number,
                _ => {}
            }
        }
        Ok(())
    });
    let makes_sense = session.minutes > 0 && session.gone < u32::from(session.minutes) * 60;
    (result.is_ok() && start.missing().is_none() && makes_sense).then_some(session)
}

pub fn save(files: &mut dyn Files, session: &Session) -> Result<(), Trouble> {
    let fields = [
        ("Day", session.day),
        ("Finished", session.finished),
        ("Stage", session.stage.place().into()),
        ("Minutes", session.minutes.into()),
        ("Gone", session.gone),
    ];
    let fields = fields.map(|(key, number)| Line::Field(key, Data::Number(number)));
    save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(fields))
}
