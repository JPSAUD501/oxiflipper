// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Fault, Line, Part};
use oxiflipper_nfc::file::{Head, Load, NO_ROOM, Stored};
use oxiflipper_nfc::{Protocol, blocks};

use crate::{Container, Tag, Version};

const SIZE: &str = "NDEF Data Size";
const DATA: &str = "NDEF Data";
/// How much of the message is in a line.
const IN_A_LINE: usize = 16;
const VERSION: &str = "PICC Version";

/// Momentum's file has no place for these, and it opens one that has them. They are only there when they say something.
const OUR_CONTAINER: &str = "Oxiflipper container";
const OUR_VERSION: &str = "Oxiflipper PICC version";
const OUR_LENGTH: &str = "Oxiflipper message size";
/// What the card did not say, such as when it left too soon.
const UNKNOWN: &str = "??";

impl Stored for Tag<'_> {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        match (&self.container, &self.version) {
            (None, Some(version)) if version.is_ntag4xx() => Protocol::Ntag4xx,
            _ => Protocol::Type4,
        }
    }

    fn uid(&self) -> &[u8] {
        self.identity.uid.bytes()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        let is_chip = self.protocol() == Protocol::Ntag4xx;
        let version = self.version.as_ref().map(|version| Data::Bytes(&version.0));
        let comment = if is_chip { "NTAG4xx specific data" } else { "Type 4 Tag specific data" };
        let chip = version.filter(|_| is_chip).map(|version| Line::Field(VERSION, version));
        let size = (!is_chip).then_some(Line::Field(SIZE, Data::Number(self.message().len() as u32)));
        let data = self.message().chunks(IN_A_LINE).map(|bytes| Line::Field(DATA, Data::Bytes(bytes)));
        let container = self.container.as_ref().filter(|container| **container != Container::DEFAULT);
        let length = if self.is_length_told { Data::Number(self.length.into()) } else { Data::Text(UNKNOWN) };
        let ours = [
            match self.container {
                None => (!is_chip).then_some(Line::Field(OUR_CONTAINER, Data::Text(UNKNOWN))),
                Some(_) => container.map(|container| Line::Field(OUR_CONTAINER, Data::Items(container))),
            },
            version.filter(|_| !is_chip).map(|version| Line::Field(OUR_VERSION, version)),
            (self.is_cut() && !is_chip).then_some(Line::Comment(NO_ROOM)),
            (!self.is_whole() && !is_chip).then_some(Line::Field(OUR_LENGTH, length)),
        ];
        let start = [Some(Line::Comment(comment)), chip, size];
        let base = self.identity.lines().chain(self.ats.lines());
        base.chain(start.into_iter().flatten()).chain(data).chain(ours.into_iter().flatten())
    }
}

/// Reads the part of a file that belongs to a Type 4 Tag or an NTAG 4xx.
///
/// A tag that was not finished well is empty. One with a message that there is no room for has the start of it, and says how
/// long all of it is.
#[derive(Debug)]
pub struct Loading<'r, 'a> {
    tag: &'r mut Tag<'a>,
    base: blocks::Loading,
    is_chip: bool,
    size: Option<u16>,
    /// None is when the file has no such line, and then its message is a whole one.
    length: Option<Option<u16>>,
    has_no_container: bool,
}

impl<'r, 'a> Loading<'r, 'a> {
    pub fn new(tag: &'r mut Tag<'a>) -> Self {
        Self {
            tag,
            base: blocks::Loading::default(),
            is_chip: false,
            size: None,
            length: None,
            has_no_container: false,
        }
    }

    fn complete(&mut self) -> Result<(), Fault> {
        self.base.finish()?;
        let card = self.base.card().ok_or(Fault::Missing("UID"))?;
        (self.tag.identity, self.tag.ats) = (card.identity, card.ats);
        if self.is_chip {
            return if self.tag.version.is_some() { Ok(()) } else { Err(Fault::Missing(VERSION)) };
        }
        let size = self.size.ok_or(Fault::Missing(SIZE))?;
        let kept = size.min(self.tag.room());
        if self.tag.known < kept {
            return Err(Fault::Missing(DATA));
        }
        self.tag.known = kept;
        // A file of ours says less in its size when it was cut before.
        self.tag.length = self.length.flatten().unwrap_or(0).max(size);
        self.tag.is_length_told = self.length != Some(None);
        if !self.has_no_container {
            self.tag.container.get_or_insert(Container::DEFAULT);
        }
        Ok(())
    }
}

impl Load for Loading<'_, '_> {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        self.tag.clear();
        self.is_chip = head.protocol == Protocol::Ntag4xx;
        (self.size, self.length, self.has_no_container) = (None, None, false);
        self.base.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if self.base.read(part)? {
            return Ok(true);
        }
        let Some(field) = part.field else { return Ok(false) };
        let value = field.value;
        match field.key {
            SIZE if self.size.is_none() && !self.is_chip => {
                let size = value.numbers::<u32>().one()?;
                self.size = Some(size.try_into().map_err(|_| value.error(Fault::OutOfRange))?);
            }
            DATA if !self.is_chip => {
                for byte in value.bytes() {
                    let known = usize::from(self.tag.known);
                    let byte = byte?;
                    if known < self.tag.room().into() {
                        self.tag.memory[known] = byte;
                        self.tag.known += 1;
                    }
                }
            }
            VERSION if self.is_chip && self.tag.version.is_none() => {
                self.tag.version = Some(Version(value.bytes().all()?));
            }
            OUR_VERSION if !self.is_chip && self.tag.version.is_none() => {
                self.tag.version = Some(Version(value.bytes().all()?));
            }
            OUR_CONTAINER if value.text() == Ok(UNKNOWN) => self.has_no_container = true,
            OUR_CONTAINER if !self.is_chip && self.tag.container.is_none() => {
                let bytes: [u8; Container::LENGTH] = value.bytes().all()?;
                self.tag.container = Some(Container::read(&bytes).ok_or(value.error(Fault::Unknown))?);
            }
            OUR_LENGTH if self.length.is_none() && value.text() == Ok(UNKNOWN) => self.length = Some(None),
            OUR_LENGTH if self.length.is_none() => {
                let length = value.numbers::<u32>().one()?;
                self.length = Some(Some(length.try_into().map_err(|_| value.error(Fault::OutOfRange))?));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        let result = self.complete();
        if result.is_err() {
            self.tag.clear();
        }
        result
    }
}
