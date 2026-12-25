// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Line, Piece, Reader, Writer, parts};
use oxiflipper_golden::Case;
use oxiflipper_signal::{Decoder, Level, Pulse};
use oxiflipper_subghz::{BinRaw, Code, Receiver, SILENCE, Saved, Selection, SubReader};

/// What the golden files leave out, because it is the same in all of them.
pub const START: &str = "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n";

pub fn write<'a>(lines: impl IntoIterator<Item = Line<'a>>) -> String {
    let mut writer = Writer::new(lines);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("it is text"),
            length => text.extend(&piece[..length]),
        }
    }
}

pub fn open(file: &str) -> Result<Saved, Error> {
    let mut bin_raw = BinRaw::EMPTY;
    let mut reader = SubReader::new(&mut bin_raw);
    parts(file.as_bytes(), |part| reader.read(&part).map(drop))?;
    reader.finish()
}

/// The file once this code was sent from it.
pub fn updated(old: &str, code: &Code) -> String {
    let mut update = code.update();
    let mut reader = Reader::<64>::new();
    let mut text = old.as_bytes();
    while let Some(part) = reader.next(&mut text) {
        update.scan(&part);
    }
    if let Some(part) = reader.finish() {
        update.scan(&part);
    }
    let piece = |piece: Piece<'_>| match piece {
        Piece::Old(range) => old[range.start as usize..range.end as usize].to_owned(),
        Piece::New(line) => write([line]),
    };
    update.pieces().map(piece).collect()
}

pub fn pulse(signed: i32) -> Pulse {
    Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())
}

/// Listens as the device does.
pub fn hear(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Code> {
    let mut receiver = Receiver::new(Selection::ALL);
    let mut found = Vec::new();
    for pulse in pulses {
        if pulse.length() > SILENCE {
            found.extend(receiver.silence());
        }
        found.extend(receiver.feed(pulse));
    }
    found.extend(receiver.silence());
    found
}

/// As they are in the air, where two of the same level are one.
pub fn joined(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Pulse> {
    let mut joined: Vec<Pulse> = Vec::new();
    for pulse in pulses {
        match joined.last_mut() {
            Some(last) if last.level() == pulse.level() => {
                *last = Pulse::new(last.level(), last.length() + pulse.length());
            }
            _ => joined.push(pulse),
        }
    }
    joined
}

pub fn text(case: &Case, key: &str) -> String {
    String::from_utf8(case.quoted(key)).expect("it is text")
}
