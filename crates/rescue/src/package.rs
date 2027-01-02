// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Fault, Field, Header, Kind, Part, Reader, Value};

use crate::Text;

/// The name of a file of the package, which is always in its own folder.
type FileName = Text<64>;

/// What `update.fuf` says. A name that is empty is a part that the package does not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Package {
    /// The name and the version, for a person.
    pub info: Text<64>,
    /// The hardware that it is for.
    pub target: u32,
    /// The program that runs from RAM, and its sum.
    pub loader: FileName,
    pub loader_sum: u32,
    pub firmware: FileName,
    pub radio: Radio,
    pub resources: FileName,
    pub pictures: FileName,
}

/// The radio stack of a package. It is only ever compared.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Radio {
    pub file: FileName,
    pub address: u32,
    /// Major, minor, sub, branch, release, and which of the stacks it is.
    pub version: [u8; 6],
    pub sum: u32,
}

/// The option bytes that a package expects, as the chip has them: a word and its complement, sixteen times.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Options {
    pub reference: [u8; 128],
    pub compared: [u8; 128],
    /// Those that upstream would correct. Nothing here does.
    pub corrected: [u8; 128],
}

impl Options {
    /// Whether those of a chip are as they are expected, in the bits that the package cares about.
    pub fn fit(&self, there: &[u8; 128]) -> bool {
        let mut bytes = self.reference.iter().zip(&self.compared).zip(there);
        bytes.all(|((reference, mask), there)| reference & mask == there & mask)
    }
}

/// Why a description cannot be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unread {
    /// It is of another kind of file, or a line of it is missing or makes no sense.
    NotWhole,
    /// It has an older version than 2.
    TooOld(u32),
}

const DESCRIPTION: &[Kind<()>] =
    &[Kind { name: "Flipper firmware upgrade configuration", versions: 2..=u32::MAX, kind: () }];

/// Reads a description as it comes from the card, in pieces of any size.
pub struct PackageReader {
    reader: Reader<128>,
    header: Header<()>,
    is_open: bool,
    package: Package,
    options: Options,
    /// The lines that have to be there.
    seen: [bool; NEEDED],
    counts: [usize; 3],
}

const NEEDED: usize = 4;

impl Default for PackageReader {
    fn default() -> Self {
        Self::new()
    }
}

impl PackageReader {
    #[inline]
    pub fn new() -> Self {
        Self {
            reader: Reader::new(),
            header: Header::new(DESCRIPTION),
            is_open: false,
            package: Package::default(),
            options: Options { reference: [0; 128], compared: [0; 128], corrected: [0; 128] },
            seen: [false; NEEDED],
            counts: [0; 3],
        }
    }

    pub fn read(&mut self, mut text: &[u8]) -> Result<(), Unread> {
        let Self { reader, header, is_open, package, options, seen, counts } = self;
        while let Some(part) = reader.next(&mut text) {
            take(&part, header, is_open, package, options, seen, counts)?;
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<&Package, Unread> {
        let Self { reader, header, is_open, package, options, seen, counts } = self;
        if let Some(part) = reader.finish() {
            take(&part, header, is_open, package, options, seen, counts)?;
        }
        if *counts != [128; 3] && *counts != [0; 3] {
            return Err(Unread::NotWhole);
        }
        let has_something =
            [&package.firmware, &package.radio.file, &package.resources].iter().any(|name| !name.is_empty());
        if *seen == [true; NEEDED] && has_something { Ok(package) } else { Err(Unread::NotWhole) }
    }

    /// What came of it so far. That is all of it once [`finish`](Self::finish) gave it.
    pub const fn package(&self) -> &Package {
        &self.package
    }

    /// Those of the package, when it has any.
    pub fn options(&self) -> Option<&Options> {
        (self.counts == [128; 3]).then_some(&self.options)
    }
}

fn take(
    part: &Part<'_>,
    header: &mut Header<()>,
    is_open: &mut bool,
    package: &mut Package,
    options: &mut Options,
    seen: &mut [bool; NEEDED],
    counts: &mut [usize; 3],
) -> Result<(), Unread> {
    if !*is_open {
        *is_open = header
            .read(part)
            .map_err(|error| match error.fault {
                Fault::OtherVersion(version) if version < 2 => Unread::TooOld(version),
                _ => Unread::NotWhole,
            })?
            .is_some();
        return Ok(());
    }
    let Some(Field { key, value }) = part.field else { return Ok(()) };
    match key {
        "Info" => {
            // A name that is longer is cut, because it is only shown.
            let name = value.beginning();
            if part.is_first {
                let end =
                    name.char_indices().map(|(at, letter)| at + letter.len_utf8()).take_while(|end| *end <= 64).last();
                package.info = Text::of(&[&name[..end.unwrap_or(0)]]).unwrap_or_default();
            }
            seen[0] = true;
        }
        "Target" => (package.target, seen[1]) = (value.numbers().one().map_err(|_| Unread::NotWhole)?, true),
        "Loader" => (package.loader, seen[2]) = (name(value)?, true),
        "Loader CRC" => (package.loader_sum, seen[3]) = (word(value)?, true),
        "Firmware" => package.firmware = name(value)?,
        "Radio" => package.radio.file = name(value)?,
        "Radio address" => package.radio.address = word(value)?,
        "Radio version" => package.radio.version = value.bytes().all().map_err(|_| Unread::NotWhole)?,
        "Radio CRC" => package.radio.sum = word(value)?,
        "Resources" => package.resources = name(value)?,
        "Splashscreen" => package.pictures = name(value)?,
        "OB reference" => some(value, &mut options.reference, &mut counts[0])?,
        "OB mask" => some(value, &mut options.compared, &mut counts[1])?,
        "OB write mask" => some(value, &mut options.corrected, &mut counts[2])?,
        _ => {}
    }
    Ok(())
}

/// The name of a file next to the description. One that leads out of the folder is none.
fn name(value: Value<'_>) -> Result<FileName, Unread> {
    let name = value.text().map_err(|_| Unread::NotWhole)?;
    if name.contains(['/', '\\', ':']) || name == "." || name == ".." {
        return Err(Unread::NotWhole);
    }
    Text::of(&[name]).ok_or(Unread::NotWhole)
}

/// A package that has no radio stack can leave the value away.
fn word(value: Value<'_>) -> Result<u32, Unread> {
    if value.beginning().trim_ascii().is_empty() {
        return Ok(0);
    }
    Ok(u32::from_le_bytes(value.bytes().all().map_err(|_| Unread::NotWhole)?))
}

fn some(value: Value<'_>, into: &mut [u8; 128], count: &mut usize) -> Result<(), Unread> {
    for byte in value.bytes() {
        *into.get_mut(*count).ok_or(Unread::NotWhole)? = byte.map_err(|_| Unread::NotWhole)?;
        *count += 1;
    }
    Ok(())
}
