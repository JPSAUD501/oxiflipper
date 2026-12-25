// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose stays for the next time. Momentum's app forgets it.

use oxiflipper_files::{Data, Line, header};
use oxiflipper_kit::{Files, Over, Trouble, read_lines, save_lines};

use crate::palettes::PALETTES;

const FILE: &str = "gb_photo.txt";
const YES: &str = "yes";
const NO: &str = "no";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// The place in [`PALETTES`].
    pub palette: usize,
    /// A picture that was deleted says so.
    pub marks_deleted: bool,
}

impl Settings {
    /// What is not there, or makes no sense, is as in a new app.
    pub fn load(files: &mut dyn Files) -> Self {
        let mut settings = Self { palette: 0, marks_deleted: true };
        let _ = read_lines::<64>(files, FILE, |part| {
            let Some(field) = part.field else { return Ok(()) };
            let value = field.value.text()?.trim();
            match field.key {
                "Colors" => {
                    let found = PALETTES.iter().position(|palette| palette.code == value);
                    settings.palette = found.unwrap_or(settings.palette);
                }
                "Mark deleted" => settings.marks_deleted = value != NO,
                _ => {}
            }
            Ok(())
        });
        settings
    }

    pub fn save(self, files: &mut dyn Files) -> Result<(), Trouble> {
        let lines = [
            Line::Field("Colors", Data::Text(PALETTES[self.palette].code)),
            Line::Field("Mark deleted", Data::Text(if self.marks_deleted { YES } else { NO })),
        ];
        save_lines(files, FILE, Over::Itself, header("GB Photo", 1).into_iter().chain(lines))
    }
}
