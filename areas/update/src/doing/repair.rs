// SPDX-License-Identifier: GPL-3.0-only

//! Puts back the files that came with this version.

use oxiflipper_design::Text;
use oxiflipper_packages::{
    OnCard, PackageReader, Place, VERSION, Walk, beside, called, describe, path, version, version_of,
};
use oxiflipper_ports::{Missed, PlainFiles};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;
use oxiflipper_ui::Ending;
use oxiflipper_update::{Trash, Workspace, repair_files};

use super::{Doing, Until, because_of, missed};
use crate::work::{Found, Work};

pub fn repair(work: &Work, doing: Doing<'_>, space: &mut Workspace) -> Ending {
    let Work::Repair { replaces } = work else { return Ending::Failed(ProblemCode::Unsupported) };
    doing.ended(doing.is_allowed(work).and_then(|()| begin(*replaces, &doing, space)))
}

#[inline(never)]
fn begin(replaces: bool, doing: &Doing<'_>, space: &mut Workspace) -> Until<()> {
    let Doing { ports, asker, tell, .. } = doing;
    let archive = archive_of(doing)?;
    let count = |done, total| tell.progress(done, total);
    let card = &mut OnCard::new(doing.files(), Some(&count));
    card.count_to(how_much(doing, archive.as_str()).map_err(missed)?);

    let mut left = MOST_CHANGED;
    let mut changed = |name: &str| {
        // When it is time to stop, the card says so too.
        if left > 0 && doing.says(Found::Changed(Text::of(name))).is_ok() {
            left -= 1;
        }
    };
    let mut trash = Trash::new(asker.program, Some(ports.clock.date()));
    let trash = replaces.then_some(&mut trash);
    let repaired = repair_files(card, archive.as_str(), ports.needed, trash, space, &mut changed);
    let repaired = repaired.map_err(|problem| because_of(problem.reason))?;
    doing.says(Found::Repaired(repaired))
}

/// The archive is read once, and then what is on the card. The last four bytes of an archive of gzip are how large it is
/// unpacked.
#[inline(never)]
fn how_much(doing: &Doing<'_>, archive: &str) -> Result<u64, Missed> {
    let (files, mut last) = (doing.files(), [0; 4]);
    let mut file = files.open(path(archive)?)?;
    let size = file.size();
    files.read(&mut file, size.saturating_sub(4), &mut last)?;
    let parts: u64 = doing.ports.needed.files().map(|(_, file)| file.size()).sum();
    Ok(parts + size + if archive.ends_with("gz") { u32::from_le_bytes(last).into() } else { size })
}

/// The files of this version, in the first package that has them.
#[inline(never)]
fn archive_of(doing: &Doing<'_>) -> Until<Text<200>> {
    let (files, target, mut walk) = (doing.files(), doing.ports.machine.chip().target, Walk::START);
    while let Some(place) = walk.next_named(files).map_err(missed)? {
        if let Some(archive) = archive_in(files, &place, target).map_err(missed)? {
            return Ok(archive);
        }
    }
    Err(Ending::Failed(ProblemCode::NotFound))
}

/// The same, in this one.
#[inline(never)]
fn archive_in(files: PlainFiles<'_>, place: &Place, target: u32) -> Result<Option<Text<200>>, Missed> {
    let mut reader = PackageReader::new();
    match describe(files, place, &mut reader) {
        Ok(Ok(())) => {}
        Ok(Err(_)) | Err(Missed::Card(Error::NotFound)) => return Ok(None),
        Err(missed) => return Err(missed),
    }
    let package = reader.package();
    let is_this_version = version_of(called(&package.info).as_str()).is_some_and(|it| Some(it) == version(VERSION));
    let is_for_this = target == 0 || package.target == target;
    Ok((is_this_version && is_for_this && !package.resources.is_empty()).then(|| beside(place, &package.resources)))
}

/// How many of the files that were changed are told by name.
pub(crate) const MOST_CHANGED: usize = 10;
