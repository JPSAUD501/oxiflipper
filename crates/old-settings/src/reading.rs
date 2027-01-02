// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_files::{Fault, Header, Kind, Part, Reader};

use crate::checked::{self, ROOM};
use crate::options::Options;
use crate::text::NAME;
use crate::{File, Momentum, Name, Old, RadioLimits};

/// Is told the name of each value that could not be used, as the file or Momentum's code has it, and what is wrong with
/// it. [`Fault::Unknown`] is an option that this Momentum does not have, and [`Fault::TooMany`] is more than one value,
/// of which the first counts.
pub type Say<'a> = dyn FnMut(&str, Fault) + 'a;

/// Why a whole file is of no use. Momentum then goes on as if there was none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unusable {
    /// It ends before its value does.
    Cut,
    /// It is not what was written.
    Damaged,
    OtherKind,
    /// It is of a firmware that is older or newer than those that can be read.
    OtherVersion(u32),
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cut => "it ends too soon",
            Self::Damaged => "it is damaged",
            Self::OtherKind => "it is of another kind",
            Self::OtherVersion(version) => return write!(f, "it is of version {version}"),
        })
    }
}

/// Reads a file, in pieces of any size.
#[derive(Debug)]
pub struct Reading(Shape);

#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and one of these is there at a time")]
enum Shape {
    Checked { bytes: [u8; ROOM], length: usize, read: ReadChecked },
    Text { lines: Reader, text: Text },
}

type ReadChecked = fn(&[u8], &mut Say<'_>) -> Result<Old, Unusable>;

#[derive(Debug)]
struct Text {
    /// Momentum looks at what the file says it is only for the name.
    header: Option<Header<()>>,
    options: AnyOptions,
    /// The options that already had a line, a bit for each.
    seen: u64,
    trouble: Option<Unusable>,
}

#[derive(Debug)]
enum AnyOptions {
    Momentum(Momentum),
    Name(Name),
    RadioLimits(RadioLimits),
}

impl Reading {
    pub fn new(file: File) -> Self {
        let read: ReadChecked = match file {
            File::Keys => |bytes, say| checked::read(bytes, say).map(Old::Keys),
            File::Bluetooth => |bytes, say| checked::read(bytes, say).map(Old::Bluetooth),
            File::Modules => |bytes, say| checked::read(bytes, say).map(Old::Modules),
            File::Notification => |bytes, say| checked::read(bytes, say).map(Old::Notification),
            File::Desktop => |bytes, say| checked::read(bytes, say).map(Old::Desktop),
            File::Power => |bytes, say| checked::read(bytes, say).map(Old::Power),
            File::Infrared => |bytes, say| checked::read(bytes, say).map(Old::Infrared),
            File::Backlight => |bytes, say| checked::read(bytes, say).map(Old::Backlight),
            File::Momentum => return Self::text(None, AnyOptions::Momentum(Momentum::default())),
            File::Name => {
                const KINDS: &[Kind<()>] = &[NAME];
                return Self::text(Some(Header::new(KINDS)), AnyOptions::Name(Name::default()));
            }
            File::RadioLimits => return Self::text(None, AnyOptions::RadioLimits(RadioLimits::default())),
        };
        Self(Shape::Checked { bytes: [0; ROOM], length: 0, read })
    }

    const fn text(header: Option<Header<()>>, options: AnyOptions) -> Self {
        Self(Shape::Text { lines: Reader::new(), text: Text { header, options, seen: 0, trouble: None } })
    }

    pub fn read(&mut self, mut piece: &[u8], say: &mut Say<'_>) {
        match &mut self.0 {
            Shape::Checked { bytes, length, .. } => {
                let room = &mut bytes[*length..];
                let fits = piece.len().min(room.len());
                room[..fits].copy_from_slice(&piece[..fits]);
                *length += fits;
            }
            Shape::Text { lines, text } => {
                while let Some(part) = lines.next(&mut piece) {
                    text.take(&part, say);
                }
            }
        }
    }

    /// The file is over.
    pub fn finish(self, say: &mut Say<'_>) -> Result<Old, Unusable> {
        match self.0 {
            Shape::Checked { bytes, length, read } => read(&bytes[..length], say),
            Shape::Text { mut lines, mut text } => {
                if let Some(part) = lines.finish() {
                    text.take(&part, say);
                }
                text.finish()
            }
        }
    }
}

impl Text {
    fn take(&mut self, part: &Part<'_>, say: &mut Say<'_>) {
        if self.trouble.is_some() {
            return;
        }
        if let Some(header) = self.header.as_mut().filter(|header| header.missing().is_some()) {
            self.trouble = header.read(part).err().map(|error| match error.fault {
                Fault::OtherVersion(version) => Unusable::OtherVersion(version),
                Fault::OtherKind => Unusable::OtherKind,
                _ => Unusable::Damaged,
            });
            return;
        }
        let Some(field) = part.field.filter(|_| part.is_first) else { return };
        if matches!(field.key, "Filetype" | "Version") {
            // No options. Momentum writes them into the file of the limits too, and then does not look at them.
            return;
        }
        let options = self.options.any();
        let at = options.names().iter().position(|name| *name == field.key);
        let taken = match at.and_then(|at| options.option_mut(at).zip(Some(1 << at))) {
            Some((_, bit)) if self.seen & bit != 0 => Err(Fault::TooMany),
            Some((option, bit)) => {
                self.seen |= bit;
                option.take(field.value)
            }
            None => Err(Fault::Unknown),
        };
        if let Err(fault) = taken {
            say(field.key, fault);
        }
    }

    fn finish(self) -> Result<Old, Unusable> {
        if let Some(trouble) = self.trouble {
            return Err(trouble);
        }
        if self.header.is_some_and(|header| header.missing().is_some()) {
            return Err(Unusable::Cut);
        }
        Ok(match self.options {
            AnyOptions::Momentum(options) => Old::Momentum(options),
            AnyOptions::Name(options) => Old::Name(options),
            AnyOptions::RadioLimits(options) => Old::RadioLimits(options),
        })
    }
}

impl AnyOptions {
    fn any(&mut self) -> &mut dyn Options {
        match self {
            Self::Momentum(options) => options,
            Self::Name(options) => options,
            Self::RadioLimits(options) => options,
        }
    }
}
