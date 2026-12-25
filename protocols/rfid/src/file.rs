// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Fault, Field, Kind, Line, Part, Value, header};
use oxiflipper_signal::bits;

use crate::{Card, Facts, Indala26, Protocol};

pub const KINDS: &[Kind<()>] = &[Kind { name: "Flipper RFID key", versions: 1..=1, kind: () }];

const TYPE: &str = "Key type";
const DATA: &str = "Data";

/// Reads the card of a file.
#[derive(Default, Debug)]
pub struct CardReader {
    layout: Option<Layout>,
    line: u32,
    is_done: bool,
}

/// What the bytes of a file are.
#[derive(Clone, Copy, Debug)]
enum Layout {
    Card(Protocol),
    /// The name that old firmware had for Indala26, with nothing but the numbers of the card.
    I40134,
}

impl CardReader {
    pub const fn new() -> Self {
        Self { layout: None, line: 0, is_done: false }
    }

    /// Gives the card with the line that has its bytes. More of them than the protocol has are ignored, as upstream does.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<Card>, Error> {
        self.line = part.place.line;
        match (part.field, self.layout) {
            (Some(Field { key: TYPE, value }), None) => {
                self.layout = Some(match value.text()? {
                    "I40134" => Layout::I40134,
                    name => Layout::Card(Protocol::named(name).ok_or(value.error(Fault::Unknown))?),
                });
                Ok(None)
            }
            (Some(Field { key: DATA, value }), Some(layout)) if !self.is_done => {
                self.is_done = true;
                layout.read(value).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// What is wrong with a file that ended here, if it had no card.
    pub fn finish(&self) -> Option<Error> {
        let key = if self.layout.is_none() { TYPE } else { DATA };
        (!self.is_done).then_some(Error { line: self.line, fault: Fault::Missing(key) })
    }
}

impl Layout {
    fn read(self, value: Value<'_>) -> Result<Card, Error> {
        let mut data = [0; 12];
        let size = match self {
            Self::Card(protocol) => protocol.size(),
            Self::I40134 => 3,
        };
        let mut bytes = value.bytes();
        for place in &mut data[..size] {
            *place = bytes.next().ok_or(value.error(Fault::TooFew))??;
        }
        let card = match self {
            Self::Card(protocol) => Card::new(protocol, &data[..size]),
            Self::I40134 => {
                Card::of(&Facts::Indala26(Indala26 { facility: data[0], number: bits::read(&data, 8, 16) as u16 }))
            }
        };
        card.ok_or(value.error(Fault::OutOfRange))
    }
}

impl Card {
    /// All of a file with this card.
    pub fn lines(&self) -> [Line<'_>; 4] {
        let [kind, version] = header(KINDS[0].name, 1);
        let name = Line::Field(TYPE, Data::Text(self.protocol().name()));
        [kind, version, name, Line::Field(DATA, Data::Bytes(self.data()))]
    }
}
