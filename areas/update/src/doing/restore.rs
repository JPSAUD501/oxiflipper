// SPDX-License-Identifier: GPL-3.0-only

//! Puts back the settings of a copy.

use oxiflipper_app::Tell;
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Files as _, Reason, Workspace, restore_settings};

use super::{Asker, OnCard, Ports, code_of, save, until};
use crate::{
    packages::Place,
    work::{Found, Work},
};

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
    let card = &mut OnCard::new(ports.card, Some(tell));
    card.stat(from.as_str()).await.map_err(card_code)?;
    let (place, bytes) = save(card, None, ports).await?;
    tell.fact(Found::Saved { place, bytes }).await;
    let files = restore_settings(card, from.as_str(), space).await.map_err(|reason| match reason {
        Reason::Damaged | Reason::NotWhole => ProblemCode::Invalid,
        reason => code_of(reason),
    })?;
    tell.fact(Found::Restored { files }).await;
    Ok(())
}
