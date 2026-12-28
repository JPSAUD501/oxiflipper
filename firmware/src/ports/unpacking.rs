// SPDX-License-Identifier: GPL-3.0-only

use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use oxiflipper_card::State;
use oxiflipper_device::Unpacked;
use oxiflipper_services::log::Level;
use oxiflipper_update::{Extraction, Found, Workspace};

use super::files;
use crate::{arena::Arena, card::Keeper, kept::Kept, log};

/// Takes archives apart for a program, one at a time. The 40 KB that this needs are only lent while one is open.
pub struct Unpacking {
    keeper: &'static Keeper,
    arena: &'static Arena,
    open: Mutex<NoopRawMutex, Option<Open>>,
}

struct Open {
    extraction: Kept<Extraction>,
    work: Kept<Workspace>,
}

impl Unpacking {
    pub const fn new(keeper: &'static Keeper, arena: &'static Arena) -> Self {
        Self { keeper, arena, open: Mutex::new(None) }
    }

    /// Whether it is an archive, and now open.
    pub async fn open(&self, archive: &str, folder: &str) -> bool {
        let Ok(mut open) = self.open.try_lock() else { return false };
        let Some(mut work) = Kept::new(self.arena, || const { Workspace::new() }) else {
            log::say!(Level::Error, "storage", "no memory to unpack an archive");
            return false;
        };
        let Ok(mut card) = files::turn(self.keeper).await else { return false };
        let extraction = match Extraction::new(&mut *card, archive, folder, &mut work).await {
            Ok(extraction) => extraction,
            Err(why) => {
                log::say!(Level::Warning, "storage", "an archive does not open: {why:?}");
                return false;
            }
        };
        *open = Kept::new(self.arena, || extraction).map(|extraction| Open { extraction, work });
        open.is_some()
    }

    pub async fn go_on(&self, name: &mut [u8]) -> Unpacked {
        let Ok(mut open) = self.open.try_lock() else { return Unpacked::Failed };
        let Some(Open { extraction, work }) = &mut *open else { return Unpacked::Failed };
        let Ok(mut card) = files::turn(self.keeper).await else { return Unpacked::Failed };
        let (is_file, text) = match extraction.step(&mut *card, work).await {
            Ok(Found::Nothing) => return Unpacked::More,
            Ok(Found::Folder(name)) => (false, name),
            Ok(Found::File(name)) => (true, name),
            Ok(Found::End) => return Unpacked::Done,
            Err(why) => {
                log::say!(Level::Warning, "storage", "an archive does not come out: {why:?}");
                return Unpacked::Failed;
            }
        };
        let Some(room) = name.get_mut(..text.len()) else { return Unpacked::Failed };
        room.copy_from_slice(text.as_bytes());
        if is_file { Unpacked::File(text.len()) } else { Unpacked::Folder(text.len()) }
    }

    /// The memory is free after this, whatever the card does.
    pub async fn stop(&self) {
        let Ok(mut open) = self.open.try_lock() else { return };
        if let Some(Open { extraction, .. }) = &mut *open
            && let State::Ready { .. } = self.keeper.state()
            && let Ok(mut card) = files::turn(self.keeper).await
            && let Err(why) = extraction.stop(&mut *card).await
        {
            log::say!(Level::Warning, "storage", "a half file stays: {why:?}");
        }
        *open = None;
    }
}
