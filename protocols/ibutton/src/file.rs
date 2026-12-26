// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Fault, Field, Kind, Line, Part, Value, header};

use crate::{Cyfral, Dallas, Image, Key, Memory, MemoryKind, Metakom, Model, Protocol, Rom};

pub const KINDS: &[Kind<()>] = &[Kind { name: "Flipper iButton key", versions: 1..=2, kind: () }];

/// The version that is written. An old file becomes one of these when it is saved again.
const VERSION: u32 = 2;

const PROTOCOL: &str = "Protocol";
const PROTOCOL_OF_1: &str = "Key type";
const ROM: &str = "Rom Data";
/// The number of any key in version 1, and of those that are not of Dallas in version 2.
const DATA: &str = "Data";

/// Reads the key of a file, and its memory into the room that it was given.
#[derive(Debug)]
pub struct KeyReader<'a> {
    is_old: bool,
    memory: &'a mut Memory,
    line: u32,
    needs: Needs,
}

/// What comes next. Anything else in between is skipped, as upstream does.
#[derive(Clone, Copy, Debug)]
enum Needs {
    Protocol,
    Number(Protocol),
    /// The memory of this key, from this byte on. It is too long for one part of a line.
    Memory(Key, usize),
    Nothing,
}

impl<'a> KeyReader<'a> {
    /// The version is the one that the header of the file has, one of those in [`KINDS`].
    pub const fn new(version: u32, memory: &'a mut Memory) -> Self {
        Self { is_old: version == 1, memory, line: 0, needs: Needs::Protocol }
    }

    /// Gives the key once it is complete. More bytes than it has are ignored, as upstream does.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<Key>, Error> {
        self.line = part.place.line;
        let (Some(Field { key, value }), Some(wanted)) = (part.field, self.field()) else { return Ok(None) };
        if key != wanted {
            return Ok(None);
        }
        let key = match self.needs {
            Needs::Protocol => {
                let protocol = named(value.text()?).ok_or(value.error(Fault::Unknown))?;
                if self.is_old && protocol.memory().is_some() {
                    return Err(value.error(Fault::OtherVersion(1)));
                }
                self.needs = Needs::Number(protocol);
                return Ok(None);
            }
            Needs::Number(protocol) => {
                let key = number(protocol, value)?;
                if protocol.memory().is_some() {
                    self.needs = Needs::Memory(key, 0);
                    return Ok(None);
                }
                key
            }
            Needs::Memory(key, mut at) => {
                let size = key.protocol().memory().map_or(0, |(_, size)| size);
                for (place, byte) in self.memory[at..size].iter_mut().zip(value.bytes()) {
                    *place = byte?;
                    at += 1;
                }
                self.needs = Needs::Memory(key, at);
                if at < size {
                    return if part.is_last { Err(value.error(Fault::TooFew)) } else { Ok(None) };
                }
                key
            }
            Needs::Nothing => return Ok(None),
        };
        self.needs = Needs::Nothing;
        Ok(Some(key))
    }

    /// What is wrong with a file that ended here, if it had no whole key.
    pub fn finish(&self) -> Option<Error> {
        self.field().map(|key| Error { line: self.line, fault: Fault::Missing(key) })
    }

    fn field(&self) -> Option<&'static str> {
        match self.needs {
            Needs::Protocol => Some(if self.is_old { PROTOCOL_OF_1 } else { PROTOCOL }),
            Needs::Number(protocol) => Some(number_field(protocol, self.is_old)),
            Needs::Memory(key, _) => key.protocol().memory().map(|(kind, _)| memory_field(kind)),
            Needs::Nothing => None,
        }
    }
}

const fn number_field(protocol: Protocol, is_old: bool) -> &'static str {
    if matches!(protocol, Protocol::Dallas(_)) && !is_old { ROM } else { DATA }
}

const fn memory_field(kind: MemoryKind) -> &'static str {
    match kind {
        MemoryKind::Sram => "Sram Data",
        MemoryKind::Eeprom => "Eeprom Data",
    }
}

fn named(name: &str) -> Option<Protocol> {
    match name {
        // The names that older firmware had.
        "Dallas" => Some(Protocol::Dallas(Model::Ds1990)),
        "DSGeneric" => Some(Protocol::Dallas(Model::Generic)),
        _ => Protocol::ALL.into_iter().find(|protocol| protocol.name() == name),
    }
}

fn number(protocol: Protocol, value: Value<'_>) -> Result<Key, Error> {
    Ok(match protocol {
        Protocol::Dallas(model) => Key::Dallas(Dallas { model, rom: Rom(first(value)?) }),
        Protocol::Cyfral => Key::Cyfral(Cyfral(first(value)?)),
        Protocol::Metakom => Key::Metakom(Metakom(first(value)?)),
    })
}

fn first<const COUNT: usize>(value: Value<'_>) -> Result<[u8; COUNT], Error> {
    let mut all = [0; COUNT];
    let mut bytes = value.bytes();
    for place in &mut all {
        *place = bytes.next().ok_or(value.error(Fault::TooFew))??;
    }
    Ok(all)
}

impl Image<'_> {
    /// All of a file with this key.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        let [kind, version] = header(KINDS[0].name, VERSION);
        let protocol = self.key.protocol();
        let name = Line::Field(PROTOCOL, Data::Text(protocol.name()));
        let number = Line::Field(number_field(protocol, false), Data::Bytes(self.key.bytes()));
        let memory = protocol.memory().map(|(kind, _)| Line::Field(memory_field(kind), Data::Bytes(self.memory())));
        [kind, version, name, number].into_iter().chain(memory)
    }
}
