// SPDX-License-Identifier: GPL-3.0-only

//! The files that were not whole when the card was pulled out or the power went, and that nobody goes on with.

use core::ops::ControlFlow;

use oxiflipper_storage::{Blocks, Entry, Error, LONGEST_DRAFT, LONGEST_NAME, Name, Place, Storage, is_draft};

/// The folder that has one for each app, from the root of the card.
const APPS: &str = "apps_data";
/// For the folder of an app and a draft in it. In other letters a name can take more, and then no app of ours has it.
const ROOM: usize = APPS.len() + 1 + LONGEST_NAME + 1 + LONGEST_DRAFT;

/// Deletes the drafts that are right in this folder.
pub async fn clear<B: Blocks>(storage: &mut Storage<B>, folder: &str) -> Result<(), Error> {
    let mut from = Place::START;
    loop {
        let (mut path, mut length) = ([0; ROOM], None);
        let mut each = |entry: Entry<'_>| {
            let mut name = [0; LONGEST_DRAFT];
            if !entry.info.is_folder && entry.name.text(&mut name).is_some_and(is_draft) {
                length = join(folder, entry.name, &mut path).map(str::len);
            }
            if length.is_some() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        };
        let Some(place) = storage.list(folder, from, &mut each).await? else { return Ok(()) };
        storage.delete(str::from_utf8(&path[..length.unwrap_or(0)]).unwrap_or_default()).await?;
        from = place;
    }
}

/// Does the same in the folder of one app, and says where the next one is.
pub async fn clear_app<B: Blocks>(storage: &mut Storage<B>, from: Place) -> Result<Option<Place>, Error> {
    let (mut path, mut length) = ([0; ROOM], None);
    let mut each = |entry: Entry<'_>| {
        if length.is_some() {
            return ControlFlow::Break(());
        }
        if entry.info.is_folder {
            length = join(APPS, entry.name, &mut path).map(str::len);
        }
        ControlFlow::Continue(())
    };
    let next = storage.list(APPS, from, &mut each).await?;
    if let Some(length) = length {
        clear(storage, str::from_utf8(&path[..length]).unwrap_or_default()).await?;
    }
    Ok(next)
}

fn join<'p>(folder: &str, name: Name<'_>, path: &'p mut [u8; ROOM]) -> Option<&'p str> {
    let start = folder.len() + 1;
    path[..folder.len()].copy_from_slice(folder.as_bytes());
    path[folder.len()] = b'/';
    let end = start + name.text(&mut path[start..])?.len();
    str::from_utf8(&path[..end]).ok()
}
