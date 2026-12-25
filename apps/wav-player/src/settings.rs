// SPDX-License-Identifier: GPL-3.0-only

//! How loud, and whether a sound starts again at its end. Momentum's player keeps nothing, so there is no format to
//! follow.

use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::volume::Volume;

const FILE: &str = "player.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper WAV Player Settings", versions: 1..=1, kind: () }];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub volume: Volume,
    pub repeats: bool,
}

impl Settings {
    /// As Momentum's player always is.
    pub fn first() -> Self {
        Self { volume: Volume::new(Volume::MOST), repeats: true }
    }

    /// What the card says, or the first ones where it says nothing that makes sense.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut start = Header::new(KINDS);
        let mut settings = Self::first();
        let result: Result<(), Fault> = read_lines::<64>(files, FILE, |part| {
            start.read(&part)?;
            if let Some(field) = part.field
                && let Ok(number) = field.value.beginning().trim().parse()
            {
                match field.key {
                    "Volume" => settings.volume = Volume::new(number),
                    "Repeat" => settings.repeats = number != 0,
                    _ => {}
                }
            }
            Ok(())
        });
        if result.is_ok() && start.missing().is_none() { settings } else { Self::first() }
    }

    pub fn save(self, files: &mut dyn Files) -> Result<(), Trouble> {
        let fields = [
            Line::Field("Volume", Data::Number(self.volume.steps().into())),
            Line::Field("Repeat", Data::Number(self.repeats.into())),
        ];
        save_lines(files, FILE, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(fields))
    }
}
