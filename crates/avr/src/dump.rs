// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Deref;

use oxiflipper_files::{Data, Error, Fault, Field, Header, Kind, Line, Part, header};

use crate::{Chip, Fuse, Fuses, Memory, Signature};

pub const KINDS: &[Kind<()>] = &[Kind { name: "Flipper Dump AVR", versions: 1..=1, kind: () }];

const CHIP: &str = "Chip name";
const SIGNATURE: &str = "Signature";
const FLASH: &str = "Dump_flash";
const EEPROM: &str = "Dump_eeprom";

/// What a `.avr` file says of a chip. The memories themselves are in two files of [`hex`](crate::hex) beside it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Dump {
    /// The name that was printed on it. Other models can have the same signature, so nothing depends on it.
    pub chip: Name,
    pub signature: Signature,
    pub fuses: Fuses,
    /// The name of the file with the flash.
    pub flash: Option<Name>,
    /// The name of the file with the EEPROM. There is none when the chip has none.
    pub eeprom: Option<Name>,
}

/// A name of up to [`Name::LONGEST`] bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    bytes: [u8; Self::LONGEST],
    length: usize,
}

/// Reads a `.avr` file, part by part.
#[derive(Debug)]
pub struct DumpReader {
    header: Header<()>,
    chip: Name,
    signature: Option<Signature>,
    fuses: Fuses,
    flash: Option<Name>,
    eeprom: Option<Name>,
    line: u32,
}

impl Dump {
    /// The file for a chip that was read. When it is saved as `gate.avr`, its `name` is `gate`, and the memories go to
    /// `gate_flash.hex` and `gate_eeprom.hex`. None when the name is too long for that.
    pub fn new(chip: &Chip, fuses: Fuses, name: &str) -> Option<Self> {
        let eeprom = match chip.size(Memory::Eeprom) {
            0 => None,
            _ => Some(Name::new(&[name, "_eeprom.hex"])?),
        };
        Some(Self {
            chip: Name::new(&[chip.name])?,
            signature: chip.signature,
            fuses,
            flash: Some(Name::new(&[name, "_flash.hex"])?),
            eeprom,
        })
    }

    /// All of the file.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        let first = [Line::Field(CHIP, Data::Text(&self.chip)), Line::Field(SIGNATURE, Data::Bytes(&self.signature.0))];
        let fuses = Fuse::ALL.into_iter().filter_map(|fuse| {
            let value = self.fuses.value(fuse)?;
            Some(Line::Field(fuse.key(), Data::Bytes(value)))
        });
        let files = [(FLASH, &self.flash), (EEPROM, &self.eeprom)];
        let files = files.into_iter().filter_map(|(key, name)| Some(Line::Field(key, Data::Text(name.as_ref()?))));
        header(KINDS[0].name, 1).into_iter().chain(first).chain(fuses).chain(files)
    }
}

impl Default for DumpReader {
    fn default() -> Self {
        Self::new()
    }
}

impl DumpReader {
    pub const fn new() -> Self {
        Self {
            header: Header::new(KINDS),
            chip: Name::EMPTY,
            signature: None,
            fuses: Fuses::NONE,
            flash: None,
            eeprom: None,
            line: 1,
        }
    }

    /// Takes the next part of the file.
    pub fn read(&mut self, part: &Part<'_>) -> Result<(), Error> {
        self.line = part.place.line;
        if self.header.missing().is_some() {
            return self.header.read(part).map(|_| ());
        }
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        let name = || Name::new(&[value.text()?]).ok_or(value.error(Fault::TooLong));
        match key {
            CHIP => self.chip = name()?,
            SIGNATURE => self.signature = Some(Signature(value.bytes().all()?)),
            FLASH => self.flash = Some(name()?),
            EEPROM => self.eeprom = Some(name()?),
            _ => {
                if let Some(fuse) = Fuse::ALL.into_iter().find(|fuse| fuse.key() == key) {
                    self.fuses.set(fuse, value.bytes().one()?);
                }
            }
        }
        Ok(())
    }

    /// What the file says, when all of it was read.
    ///
    /// Whoever writes the flash needs its file, and whoever writes the fuses needs those that the chip has. What is not
    /// there is None.
    pub fn finish(&self) -> Result<Dump, Error> {
        let missing = self.header.missing().unwrap_or(Fault::Missing(SIGNATURE));
        let signature = self.signature.ok_or(Error { line: self.line, fault: missing })?;
        let Self { chip, fuses, flash, eeprom, .. } = *self;
        Ok(Dump { chip, signature, fuses, flash, eeprom })
    }
}

impl Name {
    pub const LONGEST: usize = 128;
    const EMPTY: Self = Self { bytes: [0; Self::LONGEST], length: 0 };

    fn new(parts: &[&str]) -> Option<Self> {
        let mut name = Self::EMPTY;
        for part in parts {
            let end = name.length + part.len();
            name.bytes.get_mut(name.length..end)?.copy_from_slice(part.as_bytes());
            name.length = end;
        }
        Some(name)
    }
}

impl Deref for Name {
    type Target = str;

    fn deref(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl core::fmt::Debug for Name {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(&**self, f)
    }
}
