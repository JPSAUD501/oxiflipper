// SPDX-License-Identifier: GPL-3.0-only

//! The copies of the settings: finds them, makes one, and puts one back.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_packages::{Asker, OnCard, Place, Ports, is_file};
use oxiflipper_ports::{Folder, Stop, apart};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Files as _, Workspace, check_settings, restore_settings, save_settings};

use super::{code_of, until};
use crate::work::{Found, Work};

/// Where the copies of the settings are.
const BACKUPS: Folder = Folder::new("backup");

/// Finds the copies, or makes one. It goes without a [`Workspace`].
pub async fn keep(work: &Work, ports: Ports<'_>, asker: Asker<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let does = async || {
        let card = &mut OnCard::new(ports.card, None);
        match work {
            Work::Backups => apart(|| backups(card, tell)).await,
            Work::Save { to } => {
                let (place, bytes) = apart(|| save(card, to.as_ref(), ports)).await?;
                tell.fact(Found::Saved { place, bytes }).await;
                Ok(())
            }
            _ => Err(ProblemCode::Unsupported),
        }
    };
    apart(|| until(work, asker, stop, does)).await.map_or_else(|ending| ending, |()| Ending::Done)
}

/// Puts back the settings of a copy, once those of now are in another one.
pub async fn restore(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Work::Restore { from } = work else { return Ending::Failed(ProblemCode::Unsupported) };
    apart(|| until(work, asker, stop, || begin(from, ports, space, tell)))
        .await
        .map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(
    from: &Place,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, None);
    card.stat(from.as_str()).await.map_err(card_code)?;
    apart(|| check_settings(card, from.as_str(), space)).await.map_err(code_of)?;
    let (place, bytes) = apart(|| save(card, None, ports)).await?;
    // Nothing takes the place of the settings of now before the copy of them can be read.
    apart(|| check_settings(card, place.as_str(), space)).await.map_err(|_| ProblemCode::Failed)?;
    tell.fact(Found::Saved { place, bytes }).await;
    let restored = apart(|| restore_settings(card, from.as_str(), space)).await.map_err(code_of)?;
    ports.own.chosen.restored();
    tell.fact(Found::Restored(restored)).await;
    Ok(())
}

async fn backups(card: &mut OnCard<'_, '_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let mut next = Some(InFolder::START);
    while let Some(place) = next {
        let mut found = None;
        let mut each = |name: &str, info: Info| {
            if found.is_some() {
                return ControlFlow::Break(());
            }
            found = name.strip_suffix(".tar").filter(|_| !info.is_folder).and_then(Text::whole);
            ControlFlow::Continue(())
        };
        next = match card.list("backup", place, &mut each).await {
            Err(Error::NotFound) => None,
            next => next.map_err(card_code)?,
        };
        if let Some(name) = found {
            tell.fact(Found::Backup(name)).await;
        }
    }
    Ok(())
}

/// Saves the settings, never over a file that is there, and gives where they are.
async fn save(card: &mut OnCard<'_, '_>, to: Option<&Place>, ports: Ports<'_>) -> Result<(Place, u32), ProblemCode> {
    let place = match to {
        Some(place) if is_file(card, place.as_str()).await.map_err(card_code)? => return Err(ProblemCode::Exists),
        Some(place) => place.clone(),
        None => {
            match card.files.make_folder(BACKUPS.itself()).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(card_code(error)),
            }
            let now = ports.clock.date();
            // For a computer that sorts them by name, the date is always in this order. A clock that nobody set gives
            // none.
            let day: Text<11> = if now.is_known() {
                Text::from_format(format_args!("-{:04}-{:02}-{:02}", now.year, now.month, now.day))
            } else {
                Text::default()
            };
            let day = day.as_str();
            let mut number = 1;
            loop {
                let place = if number == 1 {
                    Text::from_format(format_args!("backup/settings{day}.tar"))
                } else {
                    Text::from_format(format_args!("backup/settings{day} ({number}).tar"))
                };
                if !is_file(card, place.as_str()).await.map_err(card_code)? {
                    break place;
                }
                number += 1;
            }
        }
    };
    apart(|| ports.own.write(card)).await.map_err(card_code)?;
    let bytes = save_settings(card, place.as_str(), is_private, &mut [0; 512]).await.map_err(code_of)?;
    Ok((place, u32::try_from(bytes).unwrap_or(u32::MAX)))
}

/// What of the files of Momentum is never in a copy: the passcode, the keys, the pairings, and the rights of others.
fn is_private(name: &str) -> bool {
    const WORDS: [&str; 5] = ["passcode", "lock", "keys", "pairing", "rights"];
    // Whole words, because a clock has a lock in it.
    name.split(['.', '_', '-']).any(|part| WORDS.iter().any(|word| part.starts_with(word)))
}
