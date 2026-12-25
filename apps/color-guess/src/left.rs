// SPDX-License-Identifier: GPL-3.0-only

//! What a person left: the round that is not over, and the color that they made. Momentum's app keeps neither, so the
//! file is ours and there is no format to follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};
use oxiflipper_table::Kept;

use crate::colors::Level;

const FILE: &str = "game.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Color Guess Game", versions: 1..=1, kind: () }];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Left {
    pub round: Option<Round>,
    pub made: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Round {
    /// Its place in [`Level::ALL`].
    pub level: usize,
    pub color: u32,
    pub guess: u32,
    /// How long it goes on already, in milliseconds.
    pub time: u32,
}

impl Kept for Left {
    const NEW: Self = Self { round: None, made: 0 };

    fn read(files: &mut dyn Files) -> Result<Option<Self>, Trouble> {
        let mut start = Header::new(KINDS);
        let (mut made, mut level, mut color, mut guess, mut time) = (0, None, None, None, None);
        let result = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            let Some(field) = part.field else { return Ok(()) };
            let three =
                || field.value.bytes().all().map(|[red, green, blue]| u32::from_be_bytes([0, red, green, blue]));
            match field.key {
                "Made" => made = three()?,
                "Level" => level = Some(field.value.numbers().one()?),
                "Color" => color = Some(three()?),
                "Guess" => guess = Some(three()?),
                "Time" => time = Some(field.value.numbers().one()?),
                _ => {}
            }
            Ok(())
        });
        match result {
            Ok(()) if start.missing().is_none() => {}
            Ok(()) | Err(Fault::Content(_) | Fault::Card(Trouble::Gone)) => return Ok(None),
            Err(Fault::Card(trouble)) => return Err(trouble),
        }
        let round = level.zip(color).zip(guess).zip(time);
        let round = round.map(|(((level, color), guess), time)| Round { level, color, guess, time });
        // One that was found is over.
        let round = round.filter(|round| round.level < Level::ALL.len() && round.color != round.guess);
        Ok(Some(Self { round, made }))
    }

    fn write(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let three = |color: u32| {
            let [_, red, green, blue] = color.to_be_bytes();
            [red, green, blue]
        };
        let made = three(self.made);
        let round = self.round.as_ref().map(|round| (round, three(round.color), three(round.guess)));
        let fields = round.as_ref().map(|(round, color, guess)| {
            [
                Line::Field("Level", Data::Number(round.level as u32)),
                Line::Field("Color", Data::Bytes(color)),
                Line::Field("Guess", Data::Bytes(guess)),
                Line::Field("Time", Data::Number(round.time)),
            ]
        });
        let lines = header(KINDS[0].name, 1).into_iter().chain([Line::Field("Made", Data::Bytes(&made))]);
        save_lines(files, FILE, Over::Itself, lines.chain(fields.into_iter().flatten()))
    }
}
