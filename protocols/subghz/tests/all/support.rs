// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Line, Part, Piece, Reader, Writer};
use oxiflipper_golden::Case;
use oxiflipper_signal::{Encoder, Level, Pulse};
use oxiflipper_subghz::{
    BinRaw, Code, Codes, Engine, Press, Refused, SILENCE, Saved, Saying, Secret, Selection, SubReader,
};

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

/// Every part of a file, read with so much room for a line.
pub fn each_part<const ROOM: usize>(file: &str, mut each: impl FnMut(&Part<'_>)) {
    let mut reader = Reader::<ROOM>::new();
    let mut text = file.as_bytes();
    while let Some(part) = reader.next(&mut text) {
        each(&part);
    }
    if let Some(part) = reader.finish() {
        each(&part);
    }
}

pub fn open(file: &str) -> Result<Saved, Error> {
    open_in::<256>(file)
}

/// With so much room for a line. It reads on after an error, as nobody should.
pub fn open_in<const ROOM: usize>(file: &str) -> Result<Saved, Error> {
    let mut bin_raw = BinRaw::EMPTY;
    let mut reader = SubReader::new(Some(&mut bin_raw));
    each_part::<ROOM>(file, |part| {
        let _ = reader.read(part);
    });
    reader.finish()
}

/// The file once this code was sent from it.
pub fn updated(old: &str, code: &Code) -> String {
    let mut update = code.update();
    each_part::<64>(old, |part| update.scan(part));
    let piece = |piece: Piece<'_>| match piece {
        Piece::Old(range) => old[range.start as usize..range.end as usize].to_owned(),
        Piece::New(line) => write([line]),
    };
    update.pieces().map(piece).collect()
}

pub fn pulse(signed: i32) -> Pulse {
    Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())
}

/// The port, as whoever uses it has it.
pub fn codes() -> Box<dyn Codes> {
    Box::new(Engine::default())
}

/// What the port is ready to say. Each copy says all of it.
#[derive(Clone)]
pub struct Said(Engine);

impl Iterator for Said {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        Saying(&mut self.0).next()
    }
}

impl Encoder for Said {
    fn again(&mut self) {
        Saying(&mut self.0).again();
    }
}

pub struct Pressed {
    pub sent: Code,
    pub kept: Code,
    pub said: Said,
}

pub fn press(code: &Code, press: &Press, secret: &Secret) -> Result<Pressed, Refused> {
    let mut engine = Engine::default();
    let codes: &mut dyn Codes = &mut engine;
    let sending = codes.press(code, press, secret)?;
    Ok(Pressed { sent: sending.sent, kept: sending.kept, said: Said(engine) })
}

/// The code as it is.
pub fn say(code: &Code) -> Said {
    let mut engine = Engine::default();
    let codes: &mut dyn Codes = &mut engine;
    codes.say(code, &Secret::None).expect("it can be sent");
    Said(engine)
}

/// Listens as the device does.
pub fn hear(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Code> {
    let mut codes = codes();
    codes.listen(Selection::ALL);
    let mut found = Vec::new();
    for pulse in pulses {
        if pulse.length() > SILENCE {
            found.extend(codes.silence());
        }
        found.extend(codes.hear(pulse));
    }
    found.extend(codes.silence());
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
