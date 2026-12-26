// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_files::Header;
use oxiflipper_kit::{Fault, Files, Over, Trouble, file_named, read_lines};
use oxiflipper_rfid::{Card, CardReader, KINDS, Protocol};

use crate::codes::list;

pub const ENDS: &str = ".rfid";
/// The usual list, without its ending and with it.
const NAME: &str = "em4100_gen";
pub const LIST: &str = "em4100_gen.txt";
/// Where the RFID Fuzzer looks for its lists.
const FOLDER: &str = "/ext/lfrfid_fuzzer/";

/// Where to put a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Where Momentum's app puts it, if nothing is there.
    Usual,
    /// There, whatever is there.
    Replace,
    /// Beside the lists that are there.
    Beside,
}

/// The first two bytes of the card. None is a card of another type.
pub fn read(files: &mut dyn Files, name: &str) -> Result<Option<[u8; 2]>, Fault> {
    let (mut header, mut reader) = (Header::new(KINDS), CardReader::new());
    let (mut has_header, mut card, mut line) = (false, None, 0);
    read_lines::<128>(files, name, |part| {
        line = part.place.line;
        if !has_header {
            has_header = header.read(&part)?.is_some();
        } else if card.is_none() {
            card = reader.read(&part)?;
        }
        Ok(())
    })?;
    if let Some(fault) = header.missing() {
        return Err(oxiflipper_files::Error { line, fault }.into());
    }
    match card {
        Some(card) => Ok(start(&card)),
        None => reader.finish().map_or(Ok(None), |error| Err(error.into())),
    }
}

fn start(card: &Card) -> Option<[u8; 2]> {
    let is_one = matches!(card.protocol(), Protocol::Em4100 | Protocol::Em4100Rf32 | Protocol::Em4100Rf16);
    card.data().first_chunk().copied().filter(|_| is_one)
}

/// Says which file it is.
pub fn save(files: &mut dyn Files, start: [u8; 2], place: Place) -> Result<Line, Trouble> {
    let over = if place == Place::Replace { Over::Itself } else { Over::Nothing };
    let mut number = 1;
    loop {
        let name = match number {
            1 => Line::from_format(format_args!("{NAME}")),
            _ => Line::from_format(format_args!("{NAME} {number}")),
        };
        let folder = Line::from_format(format_args!("{FOLDER}"));
        let file = file_named(name.as_str(), ".txt", Some(&folder))?;
        match save_as(files, file.as_str(), start, over) {
            Err(Trouble::Taken) if place == Place::Beside => number += 1,
            saved => return saved.map(|()| file),
        }
    }
}

fn save_as(files: &mut dyn Files, name: &str, start: [u8; 2], over: Over) -> Result<(), Trouble> {
    let text = list(start);
    let mut rest = &text[..];
    files.save(name, over, &mut |piece| {
        let (now, later) = rest.split_at(rest.len().min(piece.len()));
        piece[..now.len()].copy_from_slice(now);
        rest = later;
        now.len()
    })
}
