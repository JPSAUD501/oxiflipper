// SPDX-License-Identifier: GPL-3.0-only

//! The file of Momentum's app. It is text, and only the type and the data in it matter.

use oxiflipper_design::Line;
use oxiflipper_files::{Data, Error, Fault as Wrong, Line as FileLine, header};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::bars::Kind;

pub const ENDS: &str = ".txt";

/// What a file has.
pub struct Saved {
    /// None for a type that is not known here.
    pub kind: Option<Kind>,
    pub data: Line,
}

pub fn read(files: &mut dyn Files, name: &str) -> Result<Saved, Fault> {
    let (mut kind, mut data, mut last_line) = (None, None, 0);
    read_lines::<512>(files, name, |part| {
        last_line = part.place.line;
        let Some(field) = part.field else { return Ok(()) };
        match field.key {
            "Type" if kind.is_none() => kind = Some(Kind::named(field.value.text()?.trim())),
            "Data" if data.is_none() => {
                let text = field.value.text()?;
                let mut line = Line::default();
                if !text.chars().all(|letter| line.push(letter)) {
                    return Err(field.value.error(Wrong::TooLong));
                }
                data = Some(line);
            }
            _ => {}
        }
        Ok(())
    })?;
    let missing = |key| Fault::Content(Error { line: last_line, fault: Wrong::Missing(key) });
    Ok(Saved { kind: kind.ok_or_else(|| missing("Type"))?, data: data.ok_or_else(|| missing("Data"))? })
}

pub fn save(files: &mut dyn Files, name: &str, over: Over, kind: Kind, data: &str) -> Result<(), Trouble> {
    let lines = [
        FileLine::Comment("Types - UPC-A, EAN-8, EAN-13, CODE-39, CODE-128, Codabar"),
        FileLine::Field("Type", Data::Text(kind.name())),
        FileLine::Field("Data", Data::Text(data)),
    ];
    save_lines(files, name, over, header("Barcode", 1).into_iter().chain(lines))
}
