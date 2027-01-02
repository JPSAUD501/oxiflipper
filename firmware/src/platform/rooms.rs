// SPDX-License-Identifier: GPL-3.0-only

//! What is on the card of the areas that are open: the files of their parts, and what an area knows while others need its
//! memory.

use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_card::{Listener, Seen, Step};
use oxiflipper_modules::{Bytes, Files, Listed};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{BadCard, SdCard};

use crate::{
    card::{Keeper, OfCard},
    from_card::{FromCard, Lent, path},
    platform::trash,
    rooms::Shelves,
};

/// A folder for the areas that made room. What is in it is only for as long as the device is on, so nothing of it is left
/// after the next start.
const AWAY: &str = "oxiflipper/away";

/// The one who does what the shelves want of the card. It waits for its turn like all others.
#[embassy_executor::task]
pub async fn run(shelves: &'static Shelves, keeper: &'static Keeper) {
    shelves.0.run(async || OnCard(keeper.files().await)).await
}

pub(super) struct OnCard(pub(super) Lent);

/// An empty file, in a folder that is made when it is not there.
fn empty(card: &mut OfCard, name: &str) -> Result<File, Error> {
    match card.delete(name) {
        Ok(()) | Err(Error::NotFound | Error::NotAFolder) => {}
        Err(error) => return Err(error),
    }
    match card.create(name) {
        Err(Error::NotFound) => {}
        made => return made,
    }
    for (at, _) in AWAY.match_indices('/').chain([(AWAY.len(), "")]) {
        match card.make_folder(AWAY.get(..at).unwrap_or_default()) {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    card.create(name)
}

impl Files for OnCard {
    type Error = Error;

    async fn part(&mut self, part: &'static Listed) -> Result<impl Bytes<Error = Error>, Error> {
        FromCard::open(&mut self.0, part.name).await
    }

    async fn write(&mut self, area: usize, at: usize, bytes: &[u8]) -> Result<(), Error> {
        let name = path(AWAY, area);
        let write = &mut |card: &mut OfCard| {
            let mut file = if at == 0 { empty(card, name.as_str())? } else { card.open(name.as_str())? };
            card.write(&mut file, at as u64, bytes).map(drop)
        };
        self.0.run(write).await
    }

    async fn read(&mut self, area: usize, at: usize, into: &mut [u8]) -> Result<(), Error> {
        let name = path(AWAY, area);
        let read = &mut |card: &mut OfCard| {
            let mut file = card.open(name.as_str())?;
            let count = card.read(&mut file, at as u64, into)?;
            if count == into.len() { Ok(()) } else { Err(Error::Changed) }
        };
        self.0.run(read).await
    }

    async fn forget(&mut self, area: usize) {
        // Where there is no card any more there is nothing to delete either.
        _ = self.0.delete(path(AWAY, area).as_str()).await;
    }
}

/// How the card is, for the shell.
pub struct Slot {
    listener: Listener<'static, CriticalSectionRawMutex>,
    /// A card that can be read, of which nobody knows yet whether something is in its trash.
    is_new: Option<u32>,
}

impl Slot {
    pub fn new(keeper: &'static Keeper) -> Self {
        Self { listener: keeper.listen(), is_new: None }
    }

    /// Hears each change once, and first how it is. Nothing is lost when this is dropped.
    pub async fn next(&mut self) -> SdCard {
        loop {
            let seen = match self.is_new {
                None => self.listener.next().await,
                Some(new) => match select(self.listener.next(), trash::news()).await {
                    Either::First(seen) => seen,
                    Either::Second((serial, has_trash)) if serial == new => {
                        self.is_new = None;
                        return SdCard::Ready { serial, has_trash };
                    }
                    // It is of the card before.
                    Either::Second(_) => continue,
                },
            };
            self.is_new = if let Seen::Ready { serial } = seen { Some(serial) } else { None };
            if self.is_new.is_none() {
                // What was said of the card that was in, which may come back.
                trash::forget();
            }
            match seen {
                Seen::Ready { .. } => {}
                Seen::Missing => return SdCard::Missing,
                Seen::Reading => return SdCard::Reading,
                Seen::Bad(Step::Start) => return SdCard::Bad(BadCard::Start),
                Seen::Bad(Step::Read) => return SdCard::Bad(BadCard::Read),
                Seen::Bad(Step::FileSystem) => return SdCard::Bad(BadCard::FileSystem),
            }
        }
    }
}
