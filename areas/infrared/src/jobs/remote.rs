// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_files::Place;
use oxiflipper_ports::{Files, Stop};
use oxiflipper_ui::Ending;

use super::{DRAFT, Failure, OTHER, Ports, Result, ending, given, go_out, named, next, open, path_of, recorded};
use crate::{
    Found, Held, Reason,
    light::{Unlit, find},
    work::{How, What, Work},
};

/// Does a work of the first part to its end, or until it is told to stop.
pub async fn run(work: &Work, ports: Ports<'_>, held: &mut Held, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let Ports { mut files, out, pins, clock, .. } = ports;
    let result = match work {
        Work::Open { path } => stop.race(|| open(&mut files, path.as_str(), held, tell)).await,
        Work::Waits => stop.race(|| waits(&mut files, tell)).await,
        Work::Module => stop.race(|| find(pins, clock, tell)).await.map(|pin| {
            drop(pin);
            Ok(())
        }),
        Work::Send { what, how, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                stop.race(|| send(&mut files, unlit, what, *how, held, stop, tell)).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// How many buttons were learned and not saved.
async fn waits(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<()> {
    let Ok(mut file) = files.open(path_of(DRAFT)?).await else { return Ok(()) };
    let (mut count, mut from) = (0, Some(Place::START));
    while let Some(place) = from {
        from = match next(files, &mut file, place, &mut []).await {
            Ok(Some(entry)) => entry.next,
            Ok(None) => break,
            // It is something all the same, and the screen that opens it says what is wrong.
            Err(_) => None,
        };
        count += 1;
    }
    if count > 0 {
        tell.fact(Found::Waits(count)).await;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, reason = "each is a thing of its own")]
async fn send(
    files: &mut Files<'_>,
    unlit: Unlit<'_>,
    what: &What,
    how: How,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let is_toggled = held.toggle();
    let kept = match what {
        What::Learned(heard) => {
            let signal = recorded(files, *heard, held).await?;
            return go_out(unlit, &signal, how, is_toggled, stop, tell).await;
        }
        What::Given(signal) => {
            let signal = given(signal, held).ok_or(Reason::Gone)?;
            return go_out(unlit, &signal, how, is_toggled, stop, tell).await;
        }
        What::Saved { path, place } => {
            let mut file = files.open(path_of(path.as_str())?).await?;
            next(files, &mut file, *place, held.room()).await?.ok_or(Reason::Gone)?.kept?
        }
        What::Named { path, name } => named(files, path.as_str(), name.as_str(), held).await?.1.kept?,
        What::Numbered { .. } | What::Typed(..) => return Err(Reason::Unsaid.into()),
    };
    go_out(unlit, &kept.signal(held).ok_or(Reason::Gone)?, how, is_toggled, stop, tell).await
}
