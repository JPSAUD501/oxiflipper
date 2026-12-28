// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{Card, Families, LONGEST_CARD};
use oxiflipper_design::{Drawing, Text};
use oxiflipper_kit::{Both, Language, License, Right as KitRight, Rights};
use oxiflipper_modules::Bytes;
use oxiflipper_ports::{
    Card as Port, Files, Path,
    mods::{Dots, Refusal, Right, Trouble},
};
use oxiflipper_storage::{Error, File};

use super::record::Record;
use crate::package::{self, Package};

/// How the file of a mod ends, and that of a script.
const MOD: &str = ".oxi";
const SCRIPT: &str = ".js";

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

fn has_end(name: &str, end: &str) -> bool {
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

/// What the list says of a file. `path` is in `apps`, or wherever else it is.
pub(super) async fn record(
    card: &dyn Port,
    whole: Path<'_>,
    path: &str,
    bytes: u32,
    language: Language,
    room: &mut [u8; LONGEST_CARD],
) -> Result<Record, Trouble> {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let mut record = Record {
        path: Text::whole(path).ok_or(Trouble::NotFound)?,
        name: Text::of(stem),
        id: Text::default(),
        purpose: Text::default(),
        folder: Text::default(),
        opens: Text::default(),
        explains: Families::default(),
        icon: None,
        bytes,
        refused: None,
        is_first: false,
    };
    if has_end(name, SCRIPT) {
        return Ok(record);
    }
    let looked = match Reader::open(card, whole).await {
        Ok(mut file) => Package::look(&mut file, room).await,
        Err(error) => Err(package::Refusal::Unread(error)),
    };
    match looked {
        Ok(package) => {
            let Card { id, name, purpose, folder, icon, opens, explains, .. } = package.card;
            // One with an id that is no name says nothing that can be believed.
            match Text::whole(id).filter(|_| !id.is_empty()) {
                Some(id) => record.id = id,
                None => (record.id, record.refused) = (Text::of(stem), Some(Refusal::Damaged)),
            }
            record.name = Text::of(both(name, language));
            record.purpose = Text::of(both(purpose, language));
            record.folder = Text::whole(folder).unwrap_or_default();
            record.opens = Text::whole(opens).unwrap_or_default();
            record.explains = explains;
            record.icon = icon.and_then(dots);
        }
        Err(refusal) => match refused(refusal) {
            Trouble::Refused(refusal) => (record.id, record.refused) = (Text::of(stem), Some(refusal)),
            // The card is there and this file is not right, which is so whatever of it cannot be read.
            Trouble::Failed => (record.id, record.refused) = (Text::of(stem), Some(Refusal::Damaged)),
            trouble => return Err(trouble),
        },
    }
    Ok(record)
}

fn dots(icon: Drawing<'_>) -> Option<Dots> {
    icon.bits().try_into().ok()
}

/// The names of licenses are the same in every language.
pub(super) fn license(license: Option<License>) -> &'static str {
    match license {
        None => "",
        Some(License::Gpl3) => "GPL 3.0",
        Some(License::Lgpl3) => "LGPL 3.0",
        Some(License::Mit) => "MIT",
        Some(License::Bsd2) => "BSD 2-Clause",
        Some(License::Bsd3) => "BSD 3-Clause",
        Some(License::Apache2) => "Apache 2.0",
        Some(License::PublicDomain) => "Public domain",
    }
}

pub(super) const fn kit_right(right: Right) -> KitRight {
    match right {
        Right::Keyboard => KitRight::Keyboard,
        Right::AllFiles => KitRight::AllFiles,
        Right::Write => KitRight::Write,
        Right::Pins => KitRight::Pins,
        Right::Radio => KitRight::Radio,
        Right::Card => KitRight::Card,
        Right::Internet => KitRight::Internet,
        Right::Accessory => KitRight::Accessory,
        Right::Terminal => KitRight::Terminal,
        Right::Identity => KitRight::Identity,
    }
}

/// These rights, with this one or without it.
pub(super) fn with(rights: Rights, right: KitRight, is_allowed: bool) -> Rights {
    let others = rights.iter().filter(|other| *other != right);
    others.chain(is_allowed.then_some(right)).fold(Rights::NONE, Rights::with)
}
