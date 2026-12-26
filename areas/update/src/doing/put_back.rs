// SPDX-License-Identifier: GPL-3.0-only

//! Puts back the settings of a copy, or the files that came with this version.

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_modules::HEADER;
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Files as _, Reason, Trash, Workspace, repair_files, restore_settings};

use super::{Asker, OnCard, Ports, Walk, beside, code_of, described, save, until};
use crate::{
    VERSION,
    packages::{Place, version},
    work::{Found, Work},
};

pub async fn put_back(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    until(work, asker, stop, || begin(work, ports, asker, space, tell))
        .await
        .map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, Some(tell));
    match work {
        Work::Restore { from } => {
            card.stat(from.as_str()).await.map_err(card_code)?;
            let (place, bytes) = save(card, None, ports).await?;
            tell.fact(Found::Saved { place, bytes }).await;
            let files = restore_settings(card, from.as_str(), space).await.map_err(|reason| match reason {
                Reason::Damaged | Reason::NotWhole => ProblemCode::Invalid,
                reason => code_of(reason),
            })?;
            tell.fact(Found::Restored { files }).await;
        }
        Work::Repair { replaces } => {
            let who = asker.is_program.then_some("");
            let mut trash = Trash::new(who, Some(ports.clock.date()));
            repair(card, replaces.then_some(&mut trash), ports, space, tell).await?;
        }
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

async fn repair(
    card: &mut OnCard<'_, '_>,
    trash: Option<&mut Trash<'_>>,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut walk = Walk::START;
    let archive = loop {
        let place = walk.next(card).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
        let Some(place) = place else { continue };
        let (package, description) = described(card, &place, ports).await.map_err(card_code)?;
        if package.wrong.is_none()
            && package.version().is_some()
            && package.version() == version(VERSION)
            && let Some(description) = description
            && !description.resources.is_empty()
        {
            break beside(&place, &description.resources);
        }
    };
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
    let repaired = repair_files(card, archive.as_str(), ports.parts, trash, space, &mut changed).await;
    let repaired = repaired.map_err(|problem| match problem.reason {
        Reason::Damaged | Reason::NotWhole => ProblemCode::Invalid,
        reason => code_of(reason),
    })?;
    for name in names.into_iter().flatten() {
        tell.fact(Found::Changed(name)).await;
    }
    tell.fact(Found::Repaired(repaired)).await;
    Ok(())
}

/// How many of the files that were changed are told by name.
pub(crate) const MOST_CHANGED: usize = 10;
