// SPDX-License-Identifier: GPL-3.0-only

//! The files of this firmware on the card, which have code of it, for plain code that stands somewhere.

use core::fmt::{Display, Write};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_design::Text;
use oxiflipper_modules::{Beside, Source};
use oxiflipper_ports::{Stand, Stopped};
use oxiflipper_storage::{Error, File};

use crate::card::{Keeper, Socket};

/// How much the card gives at once, in bytes, so that a read ends where one of its larger steps does.
const STEP: u64 = 4096;

/// The card, for whoever has it until this is dropped.
type Lent = oxiflipper_card::Files<'static, CriticalSectionRawMutex, Socket>;

/// The card, for whoever stands here and has it.
pub struct OnCard<'h> {
    pub files: Lent,
    here: Stand<'h>,
}

/// One of the files, from its first byte on.
pub struct FromCard<'c, 'h> {
    card: &'c mut OnCard<'h>,
    file: File,
    at: u64,
}

/// Nobody hears it: whoever asked is gone.
pub const fn gone(_: Stopped) -> Error {
    Error::Gone
}

impl<'h> OnCard<'h> {
    pub fn new(files: Lent, here: Stand<'h>) -> Self {
        Self { files, here }
    }

    pub fn take(keeper: &'static Keeper, here: Stand<'h>) -> Result<Self, Error> {
        Ok(Self::new(here.wait(keeper.files()).map_err(gone)?, here))
    }

    /// Waits for what these files do.
    pub fn wait<T>(&mut self, does: impl AsyncFnOnce(&mut Lent) -> Result<T, Error>) -> Result<T, Error> {
        self.here.wait(does(&mut self.files)).map_err(gone)?
    }

    /// The same with something to do meanwhile.
    pub fn wait_beside<T>(
        &mut self,
        does: impl AsyncFnOnce(&mut Lent) -> Result<T, Error>,
        beside: Beside<'_>,
    ) -> Result<T, Error> {
        self.here.wait_beside(does(&mut self.files), beside).map_err(gone)?
    }

    pub fn open<'c>(&'c mut self, folder: &str, name: impl Display) -> Result<FromCard<'c, 'h>, Error> {
        let path = path(folder, name);
        let file = self.wait(async |files| files.open(path.as_str()).await)?;
        Ok(FromCard { card: self, file, at: 0 })
    }
}

impl Source for FromCard<'_, '_> {
    type Error = Error;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Error> {
        let Self { card, file, at } = self;
        let step = STEP - *at % STEP;
        let count = into.len().min(step as usize);
        let count = card.wait_beside(async |files| files.read(file, *at, &mut into[..count]).await, beside)?;
        *at += count as u64;
        Ok(count)
    }
}

pub fn path(folder: &str, name: impl Display) -> Text<48> {
    let mut path = Text::default();
    // All of these names are short, and one that was cut would not be found.
    _ = write!(path, "{folder}/{name}");
    path
}
