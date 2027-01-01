// SPDX-License-Identifier: GPL-3.0-only

//! Puts back the files that came with this version.

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_modules::HEADER;
use oxiflipper_packages::{Asker, OnCard, Place, Ports, VERSION, Walk, beside, described, version};
use oxiflipper_ports::{Stop, apart, machine::Chip};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Files as _, Reason, Trash, Workspace, repair_files};

use super::{code_of, until};
use crate::work::{Found, Work};

pub async fn repair(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Work::Repair { replaces } = work else { return Ending::Failed(ProblemCode::Unsupported) };
    apart(|| until(work, asker, stop, || begin(*replaces, ports, asker, space, tell)))
        .await
        .map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(
    replaces: bool,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let count = |done, total| tell.progress(done, total);
    let card = &mut OnCard::new(ports.card, Some(&count));
    let mut trash = Trash::new(asker.program, Some(ports.clock.date()));
    let archive = apart(|| archive_of(card, ports.machine.chip())).await?;
    let size = card.stat(archive.as_str()).await.map_err(card_code)?.size;
    // The archive is read once, and then what is on the card. The last four bytes of an archive of gzip are how large it
    // is unpacked.
    let (mut file, mut last) = (card.open(archive.as_str()).await.map_err(card_code)?, [0; 4]);
    card.read(&mut file, size.saturating_sub(4), &mut last).await.map_err(card_code)?;
    let parts: u64 = ports.parts.iter().map(|part| u64::from(part.image + part.moves) + HEADER as u64).sum();
    let unpacked = if archive.as_str().ends_with("gz") { u32::from_le_bytes(last).into() } else { size };
    card.count_to(parts + size + unpacked);

    let mut names: [Option<Place>; MOST_CHANGED] = Default::default();
    let mut count = 0;
    let mut changed = |name: &str| {
        if let Some(place) = names.get_mut(count) {
            *place = Some(Text::of(name));
        }
        count += 1;
    };
    let trash = replaces.then_some(&mut trash);
    let repaired = apart(|| repair_files(card, archive.as_str(), ports.parts, trash, space, &mut changed)).await;
    let repaired = repaired.map_err(|problem| match problem.reason {
        Reason::Damaged | Reason::NotWhole => ProblemCode::Invalid,
        reason => code_of(reason),
    })?;
    for name in &mut names {
        let Some(name) = name.take() else { break };
        tell.fact(Found::Changed(name)).await;
    }
    tell.fact(Found::Repaired(repaired)).await;
    Ok(())
}

/// The files of this version, in the first package that has them.
async fn archive_of(card: &mut OnCard<'_, '_>, chip: Chip) -> Result<Text<200>, ProblemCode> {
    let mut walk = Walk::START;
    loop {
        let place = walk.next(card).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
        let Some(place) = place else { continue };
        let (package, description) = apart(|| described(card, &place, chip)).await.map_err(card_code)?;
        if package.wrong.is_none()
            && package.version().is_some()
            && package.version() == version(VERSION)
            && let Some(description) = description
            && !description.resources.is_empty()
        {
            return Ok(beside(&place, &description.resources));
        }
    }
}

/// How many of the files that were changed are told by name.
pub(crate) const MOST_CHANGED: usize = 10;
