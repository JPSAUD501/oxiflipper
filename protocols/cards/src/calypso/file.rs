// SPDX-License-Identifier: GPL-3.0-only

//! The file in which Metroflip keeps such a card. It has a type of its own, and Momentum's NFC app does not open it.
//!
//! Metroflip writes the words `Version` twice in one line. Here the header is as in any other file, and Metroflip opens
//! that, too: it only looks for the lines that it needs.

use core::fmt::{self, Display};
use core::iter;

use oxiflipper_files::{Data, Error, Fault, Line, Part};

use super::{File, Memory, Place};

const TYPE: (&str, &str) = ("Filetype", "Flipper Metroflip File");
const VERSION: (&str, u32) = ("Version", 1);
const DEVICE: (&str, &str) = ("Device Type", "Calypso");
const CARD: (&str, &str) = ("Card Type", "calypso");

/// The first words of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Name(&'static str),
    Record(Place),
}

impl oxiflipper_files::Key for Key {}

impl Display for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => out.write_str(name),
            Self::Record(Place { file, record }) => write!(out, "AID {:04X} FID {record:02X}", file.id()),
        }
    }
}

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self::Name(name)
    }
}

const fn text((key, value): (&'static str, &'static str)) -> Line<'static, Key> {
    Line::Field(Key::Name(key), Data::Text(value))
}

/// The whole file, for a [`Writer`](oxiflipper_files::Writer).
pub fn lines(memory: &Memory) -> impl Iterator<Item = Line<'_, Key>> {
    let head = [text(TYPE), Line::Field(Key::Name(VERSION.0), Data::Number(VERSION.1)), text(DEVICE)];
    head.into_iter().chain(records(memory))
}

/// The lines after the head, which can also be at the end of a file of another kind. [`Loading`] finds them there.
pub fn records(memory: &Memory) -> impl Iterator<Item = Line<'_, Key>> {
    let records = memory.records().map(|(place, record)| Line::Field(Key::Record(place), Data::Bytes(record)));
    iter::once(text(CARD)).chain(records)
}

/// Reads such a file, one [`Part`] after the other.
#[derive(Clone, Default, Debug)]
pub struct Loading {
    memory: Memory,
    is_calypso: bool,
}

impl Loading {
    /// Says whether it knew the line.
    pub fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        if field.key == CARD.0 {
            self.is_calypso = field.value.text()? == CARD.1;
            return Ok(true);
        }
        let Some(place) = place(field.key) else { return Ok(false) };
        // Metroflip takes the first one, too, and it asks a Rav-Kav for the same record twice.
        if self.memory.get(place).is_none() {
            self.memory.set(place, &field.value.bytes().all::<{ super::RECORD }>()?);
        }
        Ok(true)
    }

    pub fn finish(self) -> Result<Memory, Fault> {
        if !self.is_calypso {
            return Err(Fault::Missing(CARD.0));
        }
        if self.memory.network().is_none() {
            return Err(Fault::Missing("AID 2001 FID 01"));
        }
        Ok(self.memory)
    }
}

fn place(key: &str) -> Option<Place> {
    let mut words = key.split(' ');
    let mut after = |name| (words.next()? == name).then(|| words.next())?;
    let id = u16::from_str_radix(after("AID")?, 16).ok()?;
    let record = u8::from_str_radix(after("FID")?, 16).ok()?;
    let file = File::ALL.into_iter().find(|file| file.id() == id)?;
    (1..=file.records()).contains(&record).then_some(Place { file, record })
}
