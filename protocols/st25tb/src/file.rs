// SPDX-License-Identifier: GPL-3.0-only

//! The part of a file that is only of these cards.
//!
//! Every line is one of Momentum's. Only a block that was not read is ours, with `??` for its bytes. Momentum opens no file
//! with such a line, and never saves a card that was not read to the end.

use core::fmt::{self, Display, Write};

use oxiflipper_files::{Data, Error, Fault, Items, Line, Part, Value};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{Head, Load, Stored};

use crate::memory::Places;
use crate::{Identity, Memory, Model, Place};

const TYPE: &str = "ST25TB Type";
const SYSTEM: &str = "System OTP Block";
/// How a file says that a byte is not known, as Momentum does it for MIFARE Classic.
const UNKNOWN: &str = "??";

/// The first words of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Name(&'static str),
    Block(u8),
}

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self::Name(name)
    }
}

impl oxiflipper_files::Key for Key {}

impl Display for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => out.write_str(name),
            Self::Block(block) => write!(out, "Block {block}"),
        }
    }
}

/// A block that was not read.
#[derive(Debug)]
struct NotRead;

impl Items for NotRead {
    fn count(&self) -> usize {
        4
    }

    fn write(&self, _: usize, out: &mut dyn Write) -> fmt::Result {
        out.write_str(UNKNOWN)
    }
}

impl Stored for Memory {
    type Key = Key;

    fn protocol(&self) -> Protocol {
        Protocol::St25tb
    }

    fn uid(&self) -> &[u8] {
        &self.identity.uid
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Key>> {
        let start = [Line::Comment("ST25TB specific data"), Line::Field(TYPE.into(), Data::Text(self.model.name()))];
        start.into_iter().chain(self.model.places().map(|place| {
            let key = match place {
                Place::Block(block) => Key::Block(block),
                Place::System => SYSTEM.into(),
            };
            Line::Field(key, self.get(place).map_or(Data::Items(&NotRead), Data::FourBytes))
        }))
    }
}

/// Reads the part of a file that is only of these cards.
#[derive(Debug)]
pub struct Loading {
    memory: Memory,
    has_model: bool,
    /// The places that have a line.
    lines: Places,
}

impl Default for Loading {
    fn default() -> Self {
        // Until the line about the model comes, it is the one with the most blocks.
        let memory = Memory::new(Identity { uid: [0; 8] }, Model::Srix4k);
        Self { memory, has_model: false, lines: Places::none() }
    }
}

impl Loading {
    /// What the file says, once it was [over](Load::finish).
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn into_memory(self) -> Memory {
        self.memory
    }
}

/// None is for a block that was not read.
fn block(value: Value<'_>) -> Result<Option<[u8; 4]>, Error> {
    if value.words().all::<4>() == Ok([UNKNOWN; 4]) { Ok(None) } else { value.bytes().all().map(Some) }
}

impl Load for Loading {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        *self = Self::default();
        self.memory.identity.uid = head.uid[..].try_into().map_err(|_| Fault::OutOfRange)?;
        Ok(())
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        let place = match field.key {
            TYPE if !self.has_model => {
                let name = field.value.text()?;
                let model = Model::ALL.into_iter().find(|model| model.name() == name);
                self.memory.model = model.ok_or(field.value.error(Fault::Unknown))?;
                self.has_model = true;
                return Ok(true);
            }
            SYSTEM => Place::System,
            key => match key.strip_prefix("Block ").and_then(|number| number.parse().ok()) {
                Some(block) => Place::Block(block),
                None => return Ok(false),
            },
        };
        // Momentum does not look at more blocks than the model has.
        if !self.memory.model.has(place) || self.lines.has(place) {
            return Ok(false);
        }
        if let Some(bytes) = block(field.value)? {
            self.memory.set(place, bytes);
        }
        self.lines.add(place);
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        if !self.has_model {
            return Err(Fault::Missing(TYPE));
        }
        match self.memory.model.places().find(|place| !self.lines.has(*place)) {
            None => Ok(()),
            Some(Place::Block(_)) => Err(Fault::Missing("Block")),
            Some(Place::System) => Err(Fault::Missing(SYSTEM)),
        }
    }
}
