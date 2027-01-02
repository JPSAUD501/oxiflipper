// SPDX-License-Identifier: GPL-3.0-only

//! The package of an app in `apps` on the card, for a trial that opens it.

use embassy_time::Timer;
use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_ports::{Card, Folder, Missed, PlainFiles};
use oxiflipper_sandbox::{Allowed, Checked, Placed, Refusal, Source, load};
use oxiflipper_storage::File;

use crate::errand::errand;

const APPS: Folder = Folder::new("apps");

struct Stored<'f> {
    files: PlainFiles<'f>,
    file: File,
    at: u64,
}

impl<'f> Stored<'f> {
    fn open(files: PlainFiles<'f>, name: &str) -> Result<Self, Missed> {
        let file = files.open(APPS.path(name).map_err(Missed::Card)?)?;
        Ok(Self { files, file, at: 0 })
    }
}

impl Source for Stored<'_> {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, Missed> {
        let count = self.files.read(&mut self.file, self.at, into)?;
        self.at += count as u64;
        Ok(count)
    }
}

/// What the file says, once all of it was read. The card takes a moment when the device starts, so this waits for it.
pub async fn check<'r>(card: &dyn Card, name: &str, room: &'r mut [u8; LONGEST_CARD]) -> Result<Checked<'r>, Refusal> {
    while errand(|here| Stored::open(PlainFiles::new(card, here), name).is_err()).await {
        Timer::after_millis(20).await;
    }
    errand(|here| {
        let mut file = Stored::open(PlainFiles::new(card, here), name).map_err(Refusal::Unread)?;
        Checked::new(&mut file, room)
    })
    .await
}

/// Puts it where it runs, which is at `base`.
pub async fn bring(
    card: &dyn Card,
    name: &str,
    allowed: &Allowed,
    into: &mut [u8],
    base: u32,
) -> Result<Placed, Refusal> {
    errand(|here| {
        let mut file = Stored::open(PlainFiles::new(card, here), name).map_err(Refusal::Unread)?;
        load(&mut file, allowed, into, base)
    })
    .await
}
