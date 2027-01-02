// SPDX-License-Identifier: GPL-3.0-only

//! The copies of the settings: finds them, makes one, and puts one back.

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_packages::{OnCard, Place, is_file, path};
use oxiflipper_ports::{Folder, Missed, but};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Place as InFolder, Stamp};
use oxiflipper_ui::Ending;
use oxiflipper_update::{Workspace, check_settings, restore_settings, save_settings};

use super::{Doing, Until, because_of, missed};
use crate::work::{Found, Work};

/// Where the copies of the settings are.
const BACKUPS: Folder = Folder::new("backup");

/// Finds the copies, or makes one. It goes without a [`Workspace`].
pub fn keep(work: &Work, doing: Doing<'_>) -> Ending {
    let done = doing.is_allowed(work).and_then(|()| match work {
        Work::Backups => backups(&doing),
        Work::Save { to } => {
            save(&doing, to.as_ref()).and_then(|(place, bytes)| doing.says(Found::Saved { place, bytes }))
        }
        _ => Err(Ending::Failed(ProblemCode::Unsupported)),
    });
    doing.ended(done)
}

/// Puts back the settings of a copy, once those of now are in another one.
pub fn restore(work: &Work, doing: Doing<'_>, space: &mut Workspace) -> Ending {
    let Work::Restore { from } = work else { return Ending::Failed(ProblemCode::Unsupported) };
    doing.ended(doing.is_allowed(work).and_then(|()| begin(from, &doing, space)))
}

fn begin(from: &Place, doing: &Doing<'_>, space: &mut Workspace) -> Until<()> {
    let files = doing.files();
    path(from.as_str()).map_err(Missed::from).and_then(|path| files.stat(path)).map_err(missed)?;
    let card = &mut OnCard::new(files, None);
    check_settings(card, from.as_str(), space).map_err(because_of)?;
    let (place, bytes) = save(doing, None)?;
    // Nothing takes the place of the settings of now before the copy of them can be read.
    check_settings(card, place.as_str(), space).map_err(|_| Ending::Failed(ProblemCode::Failed))?;
    doing.says(Found::Saved { place, bytes })?;
    let restored = restore_settings(card, from.as_str(), space).map_err(because_of)?;
    doing.ports.own.chosen.restored();
    doing.says(Found::Restored(restored))
}

#[inline(never)]
fn backups(doing: &Doing<'_>) -> Until<()> {
    let files = doing.files();
    let mut next = Some(InFolder::START);
    while let Some(place) = next {
        let mut found = None;
        next = files
            .list(BACKUPS.itself(), place, &mut |there| {
                if found.is_some() {
                    return ControlFlow::Break(());
                }
                let is_file = !there.info.is_folder && !there.is_cut;
                found = there.name.strip_suffix(".tar").filter(|_| is_file).and_then(Text::whole);
                ControlFlow::Continue(())
            })
            .or_else(|missed| but(Error::NotFound)(missed).map(|()| None))
            .map_err(missed)?;
        if let Some(name) = found {
            doing.says(Found::Backup(name))?;
        }
    }
    Ok(())
}

/// Saves the settings, never over a file that is there, and gives where they are.
#[inline(never)]
fn save(doing: &Doing<'_>, to: Option<&Place>) -> Until<(Place, u32)> {
    let files = doing.files();
    let is_taken = |place: &Place| is_file(files, place.as_str()).map_err(missed);
    let place = match to {
        Some(place) if is_taken(place)? => return Err(Ending::Failed(ProblemCode::Exists)),
        Some(place) => place.clone(),
        None => {
            files.make_folder(BACKUPS.itself()).or_else(but(Error::Exists)).map_err(missed)?;
            let today = doing.ports.clock.date();
            let (mut place, mut number) = (named(today, 1), 1);
            while is_taken(&place)? {
                number += 1;
                place = named(today, number);
            }
            place
        }
    };
    doing.ports.own.leave(files).map_err(missed)?;
    let card = &mut OnCard::new(files, None);
    let bytes = save_settings(card, place.as_str(), &is_private, &mut [0; 512]).map_err(because_of)?;
    Ok((place, u32::try_from(bytes).unwrap_or(u32::MAX)))
}

/// For a computer that sorts them by name, the date is always in this order. A clock that nobody set gives none.
#[inline(never)]
fn named(today: Stamp, number: u64) -> Place {
    let mut name = Place::of("backup/settings");
    if today.is_known() {
        for (number, digits) in [(u64::from(today.year), 1000), (today.month.into(), 10), (today.day.into(), 10)] {
            name.push_all("-");
            let mut zeros = digits;
            while number < zeros && zeros > 1 {
                name.push_all("0");
                zeros /= 10;
            }
            name.push_number(number);
        }
    }
    if number > 1 {
        name.push_all(" (");
        name.push_number(number);
        name.push_all(")");
    }
    name.push_all(".tar");
    name
}

/// What of the files of Momentum is never in a copy: the passcode, the keys, the pairings, and the rights of others.
fn is_private(name: &str) -> bool {
    const WORDS: [&str; 5] = ["passcode", "lock", "keys", "pairing", "rights"];
    // Whole words, because a clock has a lock in it.
    name.split(['.', '_', '-']).any(|part| WORDS.iter().any(|word| part.starts_with(word)))
}
