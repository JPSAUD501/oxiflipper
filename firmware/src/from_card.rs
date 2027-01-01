// SPDX-License-Identifier: GPL-3.0-only

//! The files of this firmware on the card, which have code of it.

use core::fmt::{Display, Write};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_design::Text;
use oxiflipper_modules::{Bytes, FOLDER};
use oxiflipper_storage::{Error, File};

use crate::card::Socket;

/// How much the card gives at once, in bytes, so that a read ends where one of its larger steps does.
const STEP: u64 = 4096;

/// The card, for whoever has it until this is dropped.
pub type Lent = oxiflipper_card::Files<'static, CriticalSectionRawMutex, Socket>;

/// One of the files, from its first byte on.
pub struct FromCard<'c> {
    files: &'c mut Lent,
    file: File,
    at: u64,
}

impl<'c> FromCard<'c> {
    pub async fn open(files: &'c mut Lent, name: &str) -> Result<Self, Error> {
        let file = files.open(path(FOLDER, name).as_str()).await?;
        Ok(Self { files, file, at: 0 })
    }
}

impl Bytes for FromCard<'_> {
    type Error = Error;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        let step = STEP - self.at % STEP;
        let count = into.len().min(usize::try_from(step).unwrap_or(usize::MAX));
        let count = self.files.read(&mut self.file, self.at, &mut into[..count]).await?;
        self.at += count as u64;
        Ok(count)
    }
}

pub fn path(folder: &str, name: impl Display) -> Text<48> {
    let mut path = Text::default();
    // All of these names are short, and one that was cut would not be found.
    _ = write!(path, "{folder}/{name}");
    path
}
