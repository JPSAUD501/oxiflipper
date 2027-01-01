// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Language};
use oxiflipper_modules::Bytes;
use oxiflipper_ports::{
    Card as Port, Files, Path,
    mods::{Refusal, Trouble},
};
use oxiflipper_storage::{Error, File};
use oxiflipper_trash::measure;

use super::DATA;
use crate::package;

/// How the file of a mod ends, and that of a script.
const MOD: &str = ".oxi";
pub(super) const SCRIPT: &str = ".js";

/// Reads a package from its start on, a block at a time.
pub(super) struct Reader<'c> {
    files: Files<'c>,
    file: File,
    at: u64,
    block: [u8; 256],
    /// What of the block was not taken yet.
    left: core::ops::Range<usize>,
}

impl<'c> Reader<'c> {
    pub async fn open(card: &'c dyn Port, path: Path<'_>) -> Result<Self, Error> {
        let mut files = Files::new(card);
        let file = files.open(path).await?;
        Ok(Self { files, file, at: 0, block: [0; _], left: 0..0 })
    }

    pub fn size(&self) -> u32 {
        u32::try_from(self.file.size()).unwrap_or(u32::MAX)
    }
}

impl Bytes for Reader<'_> {
    type Error = Error;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        if self.left.is_empty() {
            if into.len() >= self.block.len() {
                let count = self.files.read(&mut self.file, self.at, into).await?;
                self.at += count as u64;
                return Ok(count);
            }
            let count = self.files.read(&mut self.file, self.at, &mut self.block).await?;
            self.at += count as u64;
            self.left = 0..count;
        }
        let from = &self.block[self.left.clone()];
        let count = from.len().min(into.len());
        into[..count].copy_from_slice(&from[..count]);
        self.left.start += count;
        Ok(count)
    }
}

pub(super) fn trouble(error: Error) -> Trouble {
    match error {
        Error::Gone | Error::Unknown => Trouble::NoCard,
        Error::NotFound => Trouble::NotFound,
        Error::Full | Error::FolderFull | Error::TooLarge | Error::NoLog => Trouble::Full,
        Error::InUse => Trouble::Busy,
        _ => Trouble::Failed,
    }
}

/// Why a package does not open, or what went wrong with the card.
pub(super) fn refused(refusal: package::Refusal<Error>) -> Trouble {
    Trouble::Refused(match refusal {
        package::Refusal::NotAnApp => Refusal::Untold,
        package::Refusal::OtherFirmware => Refusal::OtherFirmware,
        package::Refusal::TooNew => Refusal::TooNew,
        package::Refusal::TooOld => Refusal::TooOld,
        package::Refusal::Cut | package::Refusal::Changed => Refusal::Damaged,
        package::Refusal::NoRoom => Refusal::TooBig,
        package::Refusal::NotAllowed => return Trouble::Unsigned,
        package::Refusal::Unread(error) => return trouble(error),
    })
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
pub(super) async fn file_bytes(files: &mut Files<'_>, folder: &str) -> Option<u32> {
    if folder.is_empty() {
        return None;
    }
    let home = Line::from_format(format_args!("{DATA}/{folder}"));
    let all = measure(files, home.as_str(), &mut |_| {}).await.ok()?;
    (all.files > 0).then(|| u32::try_from(all.bytes).unwrap_or(u32::MAX))
}
