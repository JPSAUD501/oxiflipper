// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Language};
use oxiflipper_ports::{
    Missed, Path, PlainFiles,
    mods::{Refusal, Trouble},
};
use oxiflipper_storage::File;
use oxiflipper_trash::{Seen, plain::walk};

use super::DATA;
use crate::package::{self, Source};

/// How the file of a mod ends, and that of a script.
const MOD: &str = ".oxi";
pub(super) const SCRIPT: &str = ".js";

/// A package on the card, and how much of it was read.
pub(super) struct Stored {
    file: File,
    at: u64,
}

impl Stored {
    pub fn open(files: PlainFiles<'_>, path: Path<'_>) -> Result<Self, Missed> {
        Ok(Self { file: files.open(path)?, at: 0 })
    }

    pub fn size(&self) -> u32 {
        u32::try_from(self.file.size()).unwrap_or(u32::MAX)
    }

    /// Reads on from there.
    pub const fn on<'s>(&'s mut self, files: PlainFiles<'s>) -> Reader<'s> {
        Reader { files, stored: self }
    }
}

pub(super) struct Reader<'s> {
    files: PlainFiles<'s>,
    stored: &'s mut Stored,
}

impl Source for Reader<'_> {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, Missed> {
        let count = self.files.read(&mut self.stored.file, self.stored.at, into)?;
        self.stored.at += count as u64;
        Ok(count)
    }
}

/// Why a package does not open, or what went wrong with the card.
impl From<package::Refusal> for Trouble {
    fn from(refusal: package::Refusal) -> Self {
        Self::Refused(match refusal {
            package::Refusal::NotAnApp => Refusal::Untold,
            package::Refusal::OtherFirmware => Refusal::OtherFirmware,
            package::Refusal::TooNew => Refusal::TooNew,
            package::Refusal::TooOld => Refusal::TooOld,
            package::Refusal::Cut | package::Refusal::Changed => Refusal::Damaged,
            package::Refusal::NoRoom => Refusal::TooBig,
            package::Refusal::NotAllowed => return Self::Unsigned,
            package::Refusal::Unread(missed) => return missed.into(),
        })
    }
}

pub(super) fn has_end(name: &str, end: &str) -> bool {
    let at = name.len().checked_sub(end.len());
    at.and_then(|at| name.get(at..)).is_some_and(|other| other.eq_ignore_ascii_case(end))
}

/// Whether a file in `apps` is one that the list has.
pub(super) fn is_listed(name: &str) -> bool {
    has_end(name, MOD) || has_end(name, SCRIPT)
}

pub(super) fn both(text: Both<&str>, language: Language) -> &str {
    match language {
        Language::English => text.english,
        Language::Portuguese => text.portuguese,
    }
}

/// How much is in the folder of a mod. None when there is nothing.
pub(super) fn file_bytes(files: PlainFiles<'_>, folder: &str) -> Option<u32> {
    if folder.is_empty() {
        return None;
    }
    let (mut bytes, mut count) = (0_u64, 0);
    let all = walk(files, home(folder).as_str(), &mut |seen, _| {
        if let Seen::File(info) | Seen::TooLong(info) = seen {
            (bytes, count) = (bytes.saturating_add(info.size), count + 1);
        }
        Ok(())
    });
    (all.is_ok() && count > 0).then(|| u32::try_from(bytes).unwrap_or(u32::MAX))
}

/// The folder of a mod, from `/ext` on.
pub(super) fn home(folder: &str) -> Line {
    Line::from_format(format_args!("{DATA}/{folder}"))
}
