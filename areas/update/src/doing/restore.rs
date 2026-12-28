// SPDX-License-Identifier: GPL-3.0-only

//! Puts back the settings of a copy.

use oxiflipper_app::Tell;
use oxiflipper_packages::{Asker, OnCard, Place, Ports};
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Files as _, Workspace, check_settings, restore_settings};

use super::{code_of, save, until};
use crate::work::{Found, Work};

pub async fn restore(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Work::Restore { from } = work else { return Ending::Failed(ProblemCode::Unsupported) };
    until(work, asker, stop, || begin(from, ports, space, tell)).await.map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(
    from: &Place,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, None);
    card.stat(from.as_str()).await.map_err(card_code)?;
    check_settings(card, from.as_str(), space).await.map_err(code_of)?;
    let (place, bytes) = save(card, None, ports).await?;
    // Nothing takes the place of the settings of now before the copy of them can be read.
    check_settings(card, place.as_str(), space).await.map_err(|_| ProblemCode::Failed)?;
    tell.fact(Found::Saved { place, bytes }).await;
    let restored = restore_settings(card, from.as_str(), space).await.map_err(code_of)?;
    ports.own.chosen.restored();
    tell.fact(Found::Restored(restored)).await;
    Ok(())
}
