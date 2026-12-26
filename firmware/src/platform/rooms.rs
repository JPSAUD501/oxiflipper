// SPDX-License-Identifier: GPL-3.0-only

//! What is on the card of the areas that are open: the files of their parts, and what an area knows while others need its
//! memory.

use core::fmt::Write;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_card::{Listener, Seen, Step};
use oxiflipper_design::Text;
use oxiflipper_modules::{Bytes, FOLDER, Files, Listed};
use oxiflipper_storage::{Error, File};
use oxiflipper_trash::FOLDER as TRASH;
use oxiflipper_ui::{BadCard, SdCard};

use crate::{
    card::{self, Keeper},
    rooms::Shelves,
};

/// A folder for the areas that made room. What is in it is only for as long as the device is on, so nothing of it is left
/// after the next start.
const AWAY: &str = "oxiflipper/away";

/// What the paths of others start with, which the card itself does not know.
const CARD: &str = "/ext/";

/// How much the card gives at once, in bytes, so that a read ends where one of its larger steps does.
const STEP: u64 = 4096;

/// The one who does what the shelves want of the card. It waits for its turn like all others.
#[embassy_executor::task]
pub async fn run(shelves: &'static Shelves, keeper: &'static Keeper) {
    shelves.0.run(async || OnCard(keeper.files().await)).await
}

type Lent = oxiflipper_card::Files<'static, CriticalSectionRawMutex, card::Socket>;

struct OnCard(Lent);

struct Part<'c> {
    files: &'c mut Lent,
    file: File,
    at: u64,
}

impl Bytes for Part<'_> {
    type Error = Error;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        let step = STEP - self.at % STEP;
        let count = into.len().min(usize::try_from(step).unwrap_or(usize::MAX));
        let count = self.files.read(&mut self.file, self.at, &mut into[..count]).await?;
        self.at += count as u64;
        Ok(count)
    }
}

fn path(folder: &str, name: impl core::fmt::Display) -> Text<48> {
    let mut path = Text::default();
    // All of these names are short, and one that was cut would not be found.
    _ = write!(path, "{folder}/{name}");
    path
}

impl OnCard {
    /// An empty file, in a folder that is made when it is not there.
    async fn empty(&mut self, name: &str) -> Result<File, Error> {
        match self.0.delete(name).await {
            Ok(()) | Err(Error::NotFound | Error::NotAFolder) => {}
            Err(error) => return Err(error),
        }
        match self.0.create(name).await {
            Err(Error::NotFound) => {}
            made => return made,
        }
        for (at, _) in AWAY.match_indices('/').chain([(AWAY.len(), "")]) {
            match self.0.make_folder(&AWAY[..at]).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(error),
            }
        }
        self.0.create(name).await
    }
}

impl Files for OnCard {
    type Error = Error;

    async fn part(&mut self, part: &'static Listed) -> Result<impl Bytes<Error = Error>, Error> {
        let file = self.0.open(path(FOLDER, part.name).as_str()).await?;
        Ok(Part { files: &mut self.0, file, at: 0 })
    }

    async fn write(&mut self, area: usize, at: usize, bytes: &[u8]) -> Result<(), Error> {
        let name = path(AWAY, area);
        let mut file = if at == 0 { self.empty(name.as_str()).await? } else { self.0.open(name.as_str()).await? };
        self.0.write(&mut file, at as u64, bytes).await?;
        Ok(())
    }

    async fn read(&mut self, area: usize, at: usize, into: &mut [u8]) -> Result<(), Error> {
        let mut file = self.0.open(path(AWAY, area).as_str()).await?;
        let count = self.0.read(&mut file, at as u64, into).await?;
        if count == into.len() { Ok(()) } else { Err(Error::Changed) }
    }

    async fn forget(&mut self, area: usize) {
        // Where there is no card any more there is nothing to delete either.
        _ = self.0.delete(path(AWAY, area).as_str()).await;
    }
}

/// How the card is, for the shell.
pub struct Slot {
    keeper: &'static Keeper,
    listener: Listener<'static, CriticalSectionRawMutex>,
    /// A card that can be read, of which nobody knows yet whether something is in its trash.
    is_new: Option<u32>,
}

impl Slot {
    pub fn new(keeper: &'static Keeper) -> Self {
        Self { keeper, listener: defmt::unwrap!(keeper.listen()), is_new: None }
    }

    /// Hears each change once, and first how it is. Nothing is lost when this is dropped.
    pub async fn next(&mut self) -> SdCard {
        let serial = if let Some(serial) = self.is_new {
            serial
        } else {
            match self.listener.next().await {
                Seen::Ready { serial } => serial,
                Seen::Missing => return SdCard::Missing,
                Seen::Reading => return SdCard::Reading,
                Seen::Bad(Step::Start) => return SdCard::Bad(BadCard::Start),
                Seen::Bad(Step::Read) => return SdCard::Bad(BadCard::Read),
                Seen::Bad(Step::FileSystem) => return SdCard::Bad(BadCard::FileSystem),
            }
        };
        self.is_new = Some(serial);
        let trash = TRASH.strip_prefix(CARD).unwrap_or(TRASH);
        let has_trash = self.keeper.files().await.stat(trash).await.is_ok();
        self.is_new = None;
        SdCard::Ready { serial, has_trash }
    }
}
