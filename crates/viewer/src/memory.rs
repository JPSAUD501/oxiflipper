// SPDX-License-Identifier: GPL-3.0-only

//! What an app knows of the last time, in a file that Momentum's app does not look at.

use oxiflipper_design::Line;
use oxiflipper_files::{Data, Line as FileLine, header};
use oxiflipper_kit::{Files, Over, read_lines, save_lines};

const FILE: &str = "last.txt";

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Memory {
    /// With its folders. The app may only read it once the person chose it again.
    pub file: Option<Line>,
    /// How far into it the person was.
    pub place: u32,
    /// What the app keeps of its settings.
    pub options: u32,
}

impl Memory {
    /// Without the file, or with one that makes no sense, nothing is known. That is no trouble to anyone.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut memory = Self::default();
        let read = read_lines::<512>(files, FILE, |part| {
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                "File" => memory.file = Some(Line::from_format(format_args!("{}", field.value.text()?))),
                "Place" => memory.place = field.value.numbers().one()?,
                "Options" => memory.options = field.value.numbers().one()?,
                _ => {}
            }
            Ok(())
        });
        if read.is_ok() { memory } else { Self::default() }
    }

    /// It is only a comfort, so a card that cannot save it says nothing.
    pub fn save(&self, files: &mut dyn Files) {
        let file = self.file.as_ref().map(|file| FileLine::Field("File", Data::Text(file.as_str())));
        let numbers = [
            FileLine::Field("Place", Data::Number(self.place)),
            FileLine::Field("Options", Data::Number(self.options)),
        ];
        let lines = header("Oxiflipper last file", 1).into_iter().chain(file).chain(numbers);
        let _ = save_lines(files, FILE, Over::Itself, lines);
    }
}
