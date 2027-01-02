// SPDX-License-Identifier: GPL-3.0-only

//! What is on the card of the areas that are open: the files of their parts, and what an area knows while others need its
//! memory.

use core::future::poll_fn;

use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_card::{Listener, Seen, Step};
use oxiflipper_modules::{Beside, FOLDER, Files, Listed, Source};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{BadCard, SdCard};

use crate::{
    card::Keeper,
    errand::errand,
    from_card::{OnCard, path},
    platform::trash,
    rooms::Shelves,
};

/// A folder for the areas that made room. What is in it is only for as long as the device is on, so nothing of it is left
/// after the next start.
const AWAY: &str = "oxiflipper/away";
/// It, and the one that it is in.
const FOLDERS: [&str; 2] = ["oxiflipper", AWAY];

/// The one who does what the shelves want of the card. It waits for its turn like all others.
#[embassy_executor::task]
pub async fn run(shelves: &'static Shelves, keeper: &'static Keeper) {
    loop {
        let task = poll_fn(|cx| shelves.0.poll_task(cx)).await;
        errand(|here| OnCard::take(keeper, here).map(|mut card| shelves.0.does(task, &mut card))).await.ok();
    }
}

impl OnCard<'_> {
    /// An empty file, in a folder that is made when it is not there.
    fn empty(&mut self, name: &str) -> Result<File, Error> {
        match self.wait(async |files| files.delete(name).await) {
            Ok(()) | Err(Error::NotFound | Error::NotAFolder) => {}
            Err(error) => return Err(error),
        }
        match self.wait(async |files| files.create(name).await) {
            Err(Error::NotFound) => {}
            made => return made,
        }
        for folder in FOLDERS {
            match self.wait(async |files| files.make_folder(folder).await) {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(error),
            }
        }
        self.wait(async |files| files.create(name).await)
    }
}

impl Files for OnCard<'_> {
    type Error = Error;

    fn part(&mut self, part: &'static Listed) -> Result<impl Source<Error = Error>, Error> {
        self.open(FOLDER, part.name)
    }

    fn area(&mut self, area: usize) -> Result<impl Source<Error = Error>, Error> {
        self.open(AWAY, area)
    }

    fn write(&mut self, area: usize, at: usize, bytes: &[u8], beside: Beside<'_>) -> Result<(), Error> {
        let name = path(AWAY, area);
        let name = name.as_str();
        let mut file = if at == 0 { self.empty(name)? } else { self.wait(async |files| files.open(name).await)? };
        self.wait_beside(async |files| files.write(&mut file, at as u64, bytes).await, beside).map(drop)
    }

    fn forget(&mut self, area: usize) {
        // Where there is no card any more there is nothing to delete either.
        _ = self.wait(async |files| files.delete(path(AWAY, area).as_str()).await);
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
        Self { listener: defmt::unwrap!(keeper.listen()), is_new: None }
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
