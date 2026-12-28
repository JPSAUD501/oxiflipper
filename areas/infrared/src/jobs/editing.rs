// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::is_same_name;
use oxiflipper_files::{Part, Place};
use oxiflipper_infrared::{Edit as Change, Signal, name};
use oxiflipper_ports::{Files, Saving, Stop};
use oxiflipper_signal::Carrier;
use oxiflipper_ui::Ending;

use super::{Failure, Kept, OTHER, Ports, Result, ending, go_out, next, numbered, open, path_of, replace, scan};
use crate::{
    Found, Held, Looks, Reason,
    light::Unlit,
    work::{Edit, What, Work},
};

/// Does a work of the part that edits to its end, or until it is told to stop.
pub async fn run_editing(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Ports { mut files, out, pins, clock, .. } = ports;
    let result = match work {
        Work::Open { path } => stop.race(|| open(&mut files, path.as_str(), held, tell)).await,
        Work::Look { path, place } => stop.race(|| look(&mut files, path.as_str(), *place, held, tell)).await,
        Work::Send { what: What::Saved { path, place }, how, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                let is_toggled = held.toggle();
                let send = async || {
                    let mut file = files.open(path_of(path.as_str())?).await?;
                    let entry = next(&mut files, &mut file, *place, held.room()).await?.ok_or(Reason::Gone)?;
                    let signal = entry.kept?.signal(held).ok_or(Reason::Gone)?;
                    go_out(unlit, &signal, *how, is_toggled, stop, tell).await
                };
                stop.race(send).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        Work::Edit { path, edit, revision: None } => {
            let Some(at) = edit.at() else { return OTHER };
            match stop.race(|| change(&mut files, path.as_str(), at, edit, held, tell)).await {
                Ok(Ok(saving)) => Ok(saving.finish().await.map_err(Failure::from)),
                other => other.map(|saving| saving.map(drop)),
            }
        }
        _ => return OTHER,
    };
    ending(result, tell).await
}

async fn look(files: &mut Files<'_>, path: &str, place: Place, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut file = files.open(path_of(path)?).await?;
    let entry = next(files, &mut file, place, held.room()).await?.ok_or(Reason::Gone)?;
    let looks = match entry.kept {
        Ok(Kept::Known(message)) => Looks::Known(message),
        Ok(Kept::Raw(carrier, count)) => Looks::Raw { frequency: carrier.frequency, lengths: count as u16 },
        Err(error) => Looks::Broken(error.into()),
    };
    tell.fact(Found::Looks(looks)).await;
    Ok(())
}

/// Whether a button other than this one has the name.
pub(super) async fn is_taken(files: &mut Files<'_>, path: &str, at: usize, wanted: &str) -> Result<bool> {
    let mut file = files.open(path_of(path)?).await?;
    let mut place = 0;
    let see = |part: Part<'_>| {
        let Some(name) = name(&part) else { return ControlFlow::Continue(()) };
        place += 1;
        if place - 1 != at && is_same_name(name, wanted) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    Ok(files.read_text(&mut file, Place::START, see).await?.is_break())
}

/// What a person changes too: only the button at this place, or where it is.
pub(super) async fn change<'f>(
    files: &'f mut Files<'_>,
    path: &str,
    at: usize,
    edit: &Edit,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>> {
    let change = match edit {
        // Only a program does these.
        Edit::Insert { .. } | Edit::Replace { .. } | Edit::Recognize { .. } => return Err(Reason::Unsaid.into()),
        Edit::Rename { name, .. } => {
            if is_taken(files, path, at, name.as_str()).await? {
                let mut free = numbered(name, 2);
                for number in 3.. {
                    if !is_taken(files, path, at, free.as_str()).await? {
                        break;
                    }
                    free = numbered(name, number);
                }
                tell.fact(Found::Free(free)).await;
                return Err(Reason::Taken.into());
            }
            Change::Rename { at, name: name.as_str() }
        }
        Edit::Delete { .. } => Change::Delete { at },
        Edit::Move { to, .. } => Change::Move { from: at, to: *to },
        Edit::Carrier { frequency, .. } => {
            let mut file = files.open(path_of(path)?).await?;
            let mut from = Some(Place::START);
            let mut found = None;
            for _ in 0..=at {
                let entry = next(files, &mut file, from.ok_or(Reason::Gone)?, held.room()).await?;
                let entry = entry.ok_or(Reason::Gone)?;
                (from, found) = (entry.next, Some(entry.kept));
            }
            let Kept::Raw(carrier, count) = found.ok_or(Reason::Gone)?? else { return Err(Reason::Gone.into()) };
            let raw = held.recorded(Carrier { frequency: *frequency, ..carrier }, count).ok_or(Reason::Gone)?;
            return replace(files, path, at, Signal::Raw(raw)).await;
        }
    };
    let mut file = files.open(path_of(path)?).await?;
    let editor = scan(files, &mut file, change).await?;
    let mut pieces = editor.pieces().ok_or(Reason::Gone)?;
    let mut saving = files.save(path_of(path)?).await?;
    saving.write_pieces(&mut file, &mut pieces).await?;
    Ok(saving)
}
