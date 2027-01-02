// SPDX-License-Identifier: GPL-3.0-only

//! Puts back the files that came with this version.

use oxiflipper_design::Text;
use oxiflipper_packages::{OnCard, Place, VERSION, Walk, beside, described, path, version};
use oxiflipper_ports::Missed;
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

fn begin(replaces: bool, doing: &Doing<'_>, space: &mut Workspace) -> Until<()> {
    let Doing { ports, asker, tell, .. } = doing;
    let archive = archive_of(doing)?;
    let count = |done, total| tell.progress(done, total);
    let card = &mut OnCard::new(doing.files(), Some(&count));
    card.count_to(how_much(doing, archive.as_str()).map_err(missed)?);

    let mut names: [Option<Place>; MOST_CHANGED] = Default::default();
    let mut count = 0;
    let mut changed = |name: &str| {
        if let Some(place) = names.get_mut(count) {
            *place = Some(Text::of(name));
        }
        count += 1;
    };
    let mut trash = Trash::new(asker.program, Some(ports.clock.date()));
    let trash = replaces.then_some(&mut trash);
    let repaired = repair_files(card, archive.as_str(), ports.needed, trash, space, &mut changed);
    let repaired = repaired.map_err(|problem| because_of(problem.reason))?;
    for name in &mut names {
        let Some(name) = name.take() else { break };
        doing.says(Found::Changed(name))?;
    }
    doing.says(Found::Repaired(repaired))
}

/// The archive is read once, and then what is on the card. The last four bytes of an archive of gzip are how large it is
/// unpacked.
fn how_much(doing: &Doing<'_>, archive: &str) -> Result<u64, Missed> {
    let (files, mut last) = (doing.files(), [0; 4]);
    let mut file = files.open(path(archive)?)?;
    let size = file.size();
    files.read(&mut file, size.saturating_sub(4), &mut last)?;
    let parts: u64 = doing.ports.needed.files().map(|(_, file)| file.size()).sum();
    Ok(parts + size + if archive.ends_with("gz") { u32::from_le_bytes(last).into() } else { size })
}

/// The files of this version, in the first package that has them.
fn archive_of(doing: &Doing<'_>) -> Until<Text<200>> {
    let (files, mut walk) = (doing.files(), Walk::START);
    while let Some(place) = walk.next(files).map_err(missed)? {
        let Some(place) = Place::whole(place.as_str()) else { continue };
        let (package, description) = match described(files, &place, doing.ports.machine.chip()) {
            Err(Missed::Card(Error::NotFound)) => continue,
            described => described.map_err(missed)?,
        };
        if package.wrong.is_none()
            && package.version().is_some()
            && package.version() == version(VERSION)
            && let Some(description) = description
            && !description.resources.is_empty()
        {
            return Ok(beside(&place, &description.resources));
        }
    }
    Err(Ending::Failed(ProblemCode::NotFound))
}

/// How many of the files that were changed are told by name.
pub(crate) const MOST_CHANGED: usize = 10;
