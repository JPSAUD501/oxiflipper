// SPDX-License-Identifier: GPL-3.0-only

//! The part of a card file that every tag of ISO15693 has. The file has it as Momentum writes it, in all but one thing: a
//! tag that was not read to its end has one line more, which says what is missing. Momentum skips lines that it does not
//! know.

use core::fmt::{self, Write};

use oxiflipper_files::{Data, Error, Fault, Items, Line, Part, Value};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{Head, Load, NO_ROOM, Stored};

use crate::{Card, LARGEST_BLOCK};

const DSFID: &str = "DSFID";
const AFI: &str = "AFI";
const IC: &str = "IC Reference";
const LOCK_DSFID: &str = "Lock DSFID";
const LOCK_AFI: &str = "Lock AFI";
const COUNT: &str = "Block Count";
const SIZE: &str = "Block Size";
const DATA: &str = "Data Content";
const SECURITY: &str = "Security Status";
/// Only in our files. It has the numbers of the blocks whose zeros are none.
const MISSING: &str = "Blocks not read";
/// Only in our files, for a tag of which this was lost.
const LOST_INFO: &str = "Information not read";
const LOST_LOCKS: &str = "Locks not read";

const KEYS: [&str; 12] =
    [DSFID, AFI, IC, LOCK_DSFID, LOCK_AFI, COUNT, SIZE, DATA, SECURITY, MISSING, LOST_INFO, LOST_LOCKS];

const LINES: usize = 21;

/// Before version 4, the security status started with one byte for these two.
const OLD_LOCK_DSFID: u8 = 0x01;
const OLD_LOCK_AFI: u8 = 0x02;

/// A tag on its way into a file.
#[derive(Clone, Copy, Debug)]
pub struct Saving<'a> {
    card: &'a Card,
    data: Contents<'a>,
    security: Security<'a>,
    missing: Missing<'a>,
}

#[derive(Clone, Copy, Debug)]
struct Contents<'a>(&'a Card);

#[derive(Clone, Copy, Debug)]
struct Security<'a>(&'a Card);

#[derive(Clone, Copy, Debug)]
struct Missing<'a>(&'a Card);

impl Items for Contents<'_> {
    fn count(&self) -> usize {
        usize::from(self.0.blocks()) * usize::from(self.0.size())
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{:02X}", self.0.byte(at).unwrap_or_default())
    }
}

impl Items for Security<'_> {
    fn count(&self) -> usize {
        self.0.blocks().into()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{:02X}", self.0.block(at as u16).map_or(0, |block| block.security))
    }
}

impl Items for Missing<'_> {
    fn count(&self) -> usize {
        self.0.missing().count()
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        self.0.missing().nth(at).map_or(Ok(()), |block| write!(out, "{block}"))
    }
}

impl<'a> Saving<'a> {
    pub const fn new(card: &'a Card) -> Self {
        Self { card, data: Contents(card), security: Security(card), missing: Missing(card) }
    }

    /// Its part of a file, for whoever stands on it too.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_, &'static str>> {
        (0..LINES).filter_map(|at| self.line(at))
    }

    /// A line by its place among all that there can be. None is one that this tag does not need.
    fn line(&self, at: usize) -> Option<Line<'_, &'static str>> {
        let card = self.card;
        let byte = |key, byte: &'a Option<u8>| {
            byte.as_ref().map(|byte| Line::Field(key, Data::Bytes(core::slice::from_ref(byte))))
        };
        let (is_there, line) = match at {
            0 => (true, Line::Comment("ISO15693-3 specific data")),
            1 => (card.dsfid.is_some(), Line::Comment("Data Storage Format Identifier")),
            2 => return byte(DSFID, &card.dsfid),
            3 => (card.afi.is_some(), Line::Comment("Application Family Identifier")),
            4 => return byte(AFI, &card.afi),
            5 => (card.ic.is_some(), Line::Comment("IC Reference - Vendor specific meaning")),
            6 => return byte(IC, &card.ic),
            7 => (true, Line::Comment("Lock Bits")),
            8 => (true, Line::Field(LOCK_DSFID, Data::Switch(card.is_dsfid_locked))),
            9 => (true, Line::Field(LOCK_AFI, Data::Switch(card.is_afi_locked))),
            10 => (card.blocks() > 0, Line::Comment("Number of memory blocks, valid range = 1..256")),
            11 => (card.blocks() > 0, Line::Field(COUNT, Data::Number(card.blocks().into()))),
            12 => (card.blocks() > 0, Line::Comment("Size of a single memory block, valid range = 01...20 (hex)")),
            13 => (card.blocks() > 0, Line::Field(SIZE, Data::Bytes(core::slice::from_ref(card.size_ref())))),
            14 => (card.blocks() > 0, Line::Field(DATA, Data::Items(&self.data))),
            15 => (card.blocks() > 0, Line::Comment("Block Security Status: 01 = locked, 00 = not locked")),
            16 => (card.blocks() > 0, Line::Field(SECURITY, Data::Items(&self.security))),
            17 => (card.kept() < card.blocks(), Line::Comment(NO_ROOM)),
            18 => (card.missing().next().is_some(), Line::Field(MISSING, Data::Items(&self.missing))),
            19 => (card.has_lost_info, Line::Field(LOST_INFO, Data::Switch(true))),
            _ => (card.has_lost_locks, Line::Field(LOST_LOCKS, Data::Switch(true))),
        };
        is_there.then_some(line)
    }
}

impl Stored for Saving<'_> {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        Protocol::Iso15693_3
    }

    fn uid(&self) -> &[u8] {
        &self.card.uid
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.lines()
    }
}

/// Reads the part of a file that every tag has, into a card.
///
/// When the card has no room for all of the blocks, it has the first ones, and says that the others are missing.
#[derive(Debug)]
pub struct Loading<'a> {
    card: &'a mut Card,
    /// A bit for each of the [`KEYS`] that was there.
    seen: u16,
    /// This line was there before.
    is_again: bool,
    blocks: Option<u16>,
    size: Option<u8>,
    /// How many bytes of the data there were, and of the security status.
    data: usize,
    security: usize,
}

impl<'a> Loading<'a> {
    pub fn new(card: &'a mut Card) -> Self {
        Self { card, seen: 0, is_again: false, blocks: None, size: None, data: 0, security: 0 }
    }

    pub fn card(&self) -> &Card {
        self.card
    }

    pub fn card_mut(&mut self) -> &mut Card {
        self.card
    }

    fn has(&self, key: &str) -> bool {
        KEYS.iter().zip(0..).any(|(known, bit)| *known == key && self.seen >> bit & 1 != 0)
    }

    /// Whether the security status starts with the byte of the old files.
    fn has_old_locks(&self) -> bool {
        !(self.has(LOCK_DSFID) && self.has(LOCK_AFI))
    }

    fn format(&mut self) {
        if let (Some(blocks), Some(size)) = (self.blocks, self.size) {
            self.card.format(blocks, size);
        }
    }
}

fn byte(value: Value<'_>) -> Result<u8, Error> {
    value.bytes().one()
}

fn switch(value: Value<'_>) -> Result<bool, Error> {
    value.switches().one()
}

impl Load for Loading<'_> {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        self.card.clear();
        (self.seen, self.is_again, self.blocks, self.size, self.data, self.security) = (0, false, None, None, 0, 0);
        self.card.uid = head.uid[..].try_into().map_err(|_| Fault::OutOfRange)?;
        Ok(())
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        let Some(field) = part.field else { return Ok(false) };
        let Some(bit) = KEYS.iter().position(|key| *key == field.key) else { return Ok(false) };
        if part.is_first {
            self.is_again = self.seen >> bit & 1 != 0;
            self.seen |= 1 << bit;
        }
        if self.is_again {
            return Ok(true);
        }
        let value = field.value;
        match field.key {
            DSFID => self.card.dsfid = Some(byte(value)?),
            AFI => self.card.afi = Some(byte(value)?),
            IC => self.card.ic = Some(byte(value)?),
            LOCK_DSFID => self.card.is_dsfid_locked = switch(value)?,
            LOCK_AFI => self.card.is_afi_locked = switch(value)?,
            LOST_INFO => self.card.has_lost_info = switch(value)?,
            LOST_LOCKS => self.card.has_lost_locks = switch(value)?,
            COUNT => {
                self.blocks = Some(value.numbers().one()?);
                self.format();
            }
            SIZE => {
                let size = byte(value)?;
                if usize::from(size) > LARGEST_BLOCK {
                    return Err(value.error(Fault::OutOfRange));
                }
                self.size = Some(size);
                self.format();
            }
            DATA => {
                for byte in value.bytes() {
                    self.card.set_byte(self.data, byte?);
                    self.data += 1;
                }
            }
            // It says nothing about a tag that does not say how many blocks it has.
            SECURITY if self.card.blocks() == 0 => {}
            SECURITY => {
                for byte in value.bytes() {
                    let byte = byte?;
                    match self.security.checked_sub(usize::from(self.has_old_locks())) {
                        Some(at) => self.card.set_security(at as u16, byte),
                        None => {
                            self.card.is_dsfid_locked = byte & OLD_LOCK_DSFID != 0;
                            self.card.is_afi_locked = byte & OLD_LOCK_AFI != 0;
                        }
                    }
                    self.security += 1;
                }
                let blocks = usize::from(self.card.blocks()) + usize::from(self.has_old_locks());
                if self.security > blocks || part.is_last && self.security < blocks {
                    let is_more = self.security > blocks;
                    return Err(value.error(if is_more { Fault::TooMany } else { Fault::TooFew }));
                }
            }
            _ => {
                for block in value.numbers() {
                    self.card.forget(block?);
                }
            }
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        let bytes = usize::from(self.card.blocks()) * usize::from(self.card.size());
        match bytes {
            0 => Ok(()),
            _ if !self.has(DATA) => Err(Fault::Missing(DATA)),
            _ if self.data < bytes => Err(Fault::TooFew),
            _ => Ok(()),
        }
    }
}
