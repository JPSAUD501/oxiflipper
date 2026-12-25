// SPDX-License-Identifier: GPL-3.0-only

//! The number of a key in its file. The reader of all keys takes 8 KiB for the memory of a DS1996, and no key that can
//! be converted has a memory, so this only looks for what those have.

use oxiflipper_files::{Error, Fault as Wrong, Field, Header, Value};
use oxiflipper_ibutton::{Cyfral, Dallas, Image, KINDS, Key, Metakom, Model, Protocol};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

use crate::convert::Source;

pub const ENDS: &str = ".ibtn";
pub const FOLDER: &str = "/ext/ibutton/";

/// None is a key of Dallas already.
pub fn read(files: &mut dyn Files, name: &str) -> Result<Option<Source>, Fault> {
    let mut header = Header::new(KINDS);
    let (mut version, mut protocol, mut found, mut line) = (None, None, None, 0);
    read_lines::<128>(files, name, |part| {
        line = part.place.line;
        let Some(known) = version else {
            version = header.read(&part)?.map(|(_, version)| version);
            return Ok(());
        };
        let Some(Field { key, value }) = part.field.filter(|_| found.is_none()) else { return Ok(()) };
        match (protocol, key) {
            (None, "Key type") if known == 1 => protocol = Some(named(value)?),
            (None, "Protocol") if known != 1 => protocol = Some(named(value)?),
            (Some(Protocol::Cyfral), "Data") => found = Some(Source::Cyfral(Cyfral(first(value)?))),
            (Some(Protocol::Metakom), "Data") => found = Some(Source::Metakom(Metakom(first(value)?))),
            _ => {}
        }
        Ok(())
    })?;
    match (protocol, found) {
        (Some(Protocol::Dallas(_)), _) => Ok(None),
        (_, Some(source)) => Ok(Some(source)),
        _ => Err(Error { line, fault: header.missing().unwrap_or(Wrong::Missing("Data")) }.into()),
    }
}

pub fn save(files: &mut dyn Files, name: &str, key: Dallas) -> Result<(), Trouble> {
    let image = Image::new(Key::Dallas(key), &[]);
    save_lines(files, name, Over::Nothing, image.iter().flat_map(Image::lines))
}

fn named(value: Value<'_>) -> Result<Protocol, Error> {
    match value.text()? {
        // The names that older firmware had.
        "Dallas" | "DSGeneric" => Ok(Protocol::Dallas(Model::Generic)),
        name => Protocol::ALL.into_iter().find(|known| known.name() == name).ok_or(value.error(Wrong::Unknown)),
    }
}

fn first<const COUNT: usize>(value: Value<'_>) -> Result<[u8; COUNT], Error> {
    let (mut all, mut bytes) = ([0; COUNT], value.bytes());
    for place in &mut all {
        *place = bytes.next().ok_or(value.error(Wrong::TooFew))??;
    }
    Ok(all)
}
