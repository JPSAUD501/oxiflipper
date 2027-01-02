// SPDX-License-Identifier: GPL-3.0-only

//! The files of this firmware on the card, which have code of it, for plain code that stands somewhere.

use core::fmt::{Display, Write};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_design::Text;
use oxiflipper_modules::{Beside, Source};
use oxiflipper_ports::{Stand, Stopped};
use oxiflipper_storage::{Error, File};

use crate::card::{Keeper, OfCard, Socket};

/// How much the card gives at once, in bytes, so that a read ends where one of its larger steps does.
const STEP: u64 = 4096;

/// The card, for whoever has it until this is dropped.
type Lent = oxiflipper_card::Files<'static, CriticalSectionRawMutex, Socket>;

type Work<'w> = &'w mut dyn FnMut(&mut OfCard) -> Result<(), Error>;

/// The card, for whoever stands here and has it.
pub struct OnCard<'h> {
    files: Lent,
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

    /// Does this with the card, as one call of it, and waits for that.
    pub fn run(&mut self, work: Work<'_>) -> Result<(), Error> {
        self.run_beside(work, &mut || false)
    }

    /// The same with something to do meanwhile.
    pub fn run_beside(&mut self, work: Work<'_>, beside: Beside<'_>) -> Result<(), Error> {
        self.here.wait_beside(self.files.run(work), beside).map_err(gone)?
    }

    pub fn open<'c>(&'c mut self, folder: &str, name: impl Display) -> Result<FromCard<'c, 'h>, Error> {
        let (path, mut file) = (path(folder, name), File::NONE);
        self.run(&mut |card| {
            file = card.open(path.as_str())?;
            Ok(())
        })?;
        Ok(FromCard { card: self, file, at: 0 })
    }
}

impl Source for FromCard<'_, '_> {
    type Error = Error;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Error> {
        let Self { card, file, at } = self;
        let step = STEP - *at % STEP;
        let whole = into.len().min(step as usize);
        let into = &mut into[..whole];
        let mut count = 0;
        let read = &mut |card: &mut OfCard| {
            count = card.read(file, *at, into)?;
            Ok(())
        };
        card.run_beside(read, beside)?;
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
