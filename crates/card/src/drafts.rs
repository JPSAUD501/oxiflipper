// SPDX-License-Identifier: GPL-3.0-only

//! The files that were not whole when the card was pulled out or the power went, and that nobody goes on with.

use core::ops::ControlFlow;

use oxiflipper_storage::{Act, Blocks, Entry, Error, LONGEST_DRAFT, LONGEST_NAME, Name, Place, Volume, is_draft};

/// The folder that has one for each app, from the root of the card.
const APPS: &str = "apps_data";
/// For the folder of an app and a draft in it. In other letters a name can take more, and then no app of ours has it.
const ROOM: usize = APPS.len() + 1 + LONGEST_NAME + 1 + LONGEST_DRAFT;

/// Deletes the drafts that are right in this folder.
pub fn clear<B: Blocks>(card: &mut Volume<B>, folder: &str) -> Result<(), Error> {
    let mut place = Some(Place::START);
    loop {
        let mut path = Path::new(folder);
        let mut each = |entry: Entry<'_>| {
            let mut name = [0; LONGEST_DRAFT];
            let is_one = !entry.info.is_folder && entry.name.text(&mut name).is_some_and(is_draft);
            if is_one && path.add(entry.name) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        };
        card.act(Act::List(folder, &mut place, &mut each))?;
        if place.is_none() {
            return Ok(());
        }
        card.act(Act::Delete(path.text()))?;
    }
}

/// Does the same in the folder of one app, and says where the next one is.
pub fn clear_app<B: Blocks>(card: &mut Volume<B>, from: Place) -> Result<Option<Place>, Error> {
    let (mut path, mut place, mut is_found) = (Path::new(APPS), Some(from), false);
    let mut each = |entry: Entry<'_>| {
        if is_found {
            return ControlFlow::Break(());
        }
        is_found = entry.info.is_folder && path.add(entry.name);
        ControlFlow::Continue(())
    };
    card.act(Act::List(APPS, &mut place, &mut each))?;
    if is_found {
        clear(card, path.text())?;
    }
    Ok(place)
}

/// A folder, and then something in it.
struct Path {
    bytes: [u8; ROOM],
    length: usize,
}

impl Path {
    fn new(folder: &str) -> Self {
        let mut bytes = [0; ROOM];
        bytes[..folder.len()].copy_from_slice(folder.as_bytes());
        bytes[folder.len()] = b'/';
        Self { bytes, length: folder.len() + 1 }
    }

    /// False when it has no room.
    fn add(&mut self, name: Name<'_>) -> bool {
        let name = name.text(&mut self.bytes[self.length..]).map(str::len);
        self.length += name.unwrap_or(0);
        name.is_some()
    }

    fn text(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}
