// SPDX-License-Identifier: GPL-3.0-only

//! The file of Momentum's app. It is text, and only the format and the cuts in it matter.

use oxiflipper_design::Line;
use oxiflipper_files::{Data, Error, Fault as Wrong, Line as FileLine, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::key::Key;

pub const ENDS: &str = ".keycopy";
const KIND: &str = "Flipper Key Copier File";
const FORMAT: &str = "Format Name";
const PATTERN: &str = "Bitting Pattern";

pub fn read(files: &mut dyn Files, name: &str) -> Result<Key, Fault> {
    let (mut format, mut pattern, mut last_line) = (None::<Line>, None::<(Line, u32)>, 0);
    read_lines::<256>(files, name, |part| {
        last_line = part.place.line;
        let Some(field) = part.field else { return Ok(()) };
        match field.key {
            // Momentum's app does not look at it, so a file without it opens as well.
            "Filetype" if field.value.text()? != KIND => return Err(field.value.error(Wrong::OtherKind)),
            FORMAT if format.is_none() => format = Some(line(field.value.text()?)),
            PATTERN if pattern.is_none() => pattern = Some((line(field.value.text()?), last_line)),
            _ => {}
        }
        Ok(())
    })?;
    let missing = |key| Error { line: last_line, fault: Wrong::Missing(key) };
    let format = format.ok_or_else(|| missing(FORMAT))?;
    let (pattern, line) = pattern.ok_or_else(|| missing(PATTERN))?;
    Key::parse(format.as_str().trim(), pattern.as_str()).map_err(|fault| Fault::Content(Error { line, fault }))
}

pub fn save(files: &mut dyn Files, name: &str, over: Over, key: &Key) -> Result<(), Trouble> {
    let (format, pattern) = (key.format(), key.pattern());
    let lines = [
        FileLine::Field("Manufacturer", Data::Text(format.maker)),
        FileLine::Field(FORMAT, Data::Text(format.name)),
        FileLine::Field("Data Sheet", Data::Text(format.sheet)),
        FileLine::Field("Number of Pins", Data::Number(format.cuts.into())),
        FileLine::Field("Maximum Adjacent Cut Specification (MACS)", Data::Number(format.neighbors.into())),
        FileLine::Field(PATTERN, Data::Text(pattern.as_str())),
    ];
    save_lines(files, name, over, header(KIND, 1).into_iter().chain(lines))
}

pub fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}
