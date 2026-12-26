// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_files::{Part, Place, header};
use oxiflipper_infrared::{Edit as Change, File as Kind, KINDS, Signal, name};
use oxiflipper_ports::{Files, Saving, Stop};
use oxiflipper_signal::Carrier;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::Ending;

use super::{
    FNV, Failure, Kept, OTHER, Ports, Reading, Result, digest_all, ending, given, go_out, kind, named, next, numbered,
    open, path_of, replace, scan,
};
use crate::{
    Found, Held, Looks, Reason,
    light::Unlit,
    work::{Edit, Given, ROWS, What, Which, Work, row},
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
        Work::List { path, name, from } => {
            stop.race(|| facts(&mut files, path.as_str(), name.as_str(), *from, held, tell)).await
        }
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
        Work::Edit { path, edit, revision } => {
            let path = path.as_str();
            let saved = match stop.race(|| change(&mut files, path, edit, *revision, held, tell)).await {
                Ok(Ok(saving)) => Ok(saving.finish().await.map_err(Failure::from)),
                other => other.map(|saving| saving.map(drop)),
            };
            if let (Ok(Ok(())), Some(_), false) = (&saved, revision, matches!(edit, Edit::Insert { .. })) {
                // It is changed, also when nobody can say what is there now.
                let _ = stop.race(|| facts(&mut files, path, "", 1, held, tell)).await;
            }
            saved
        }
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// Another number whenever the file says something else. It is never 0, which a program says for any.
async fn revision(files: &mut Files<'_>, file: &mut File) -> Result<u32> {
    let (mut digest, mut at, mut bytes) = (FNV, 0, [0; 128]);
    loop {
        let count = files.read(file, at, &mut bytes).await?;
        if count == 0 {
            return Ok(digest.max(1));
        }
        digest = digest_all(digest, &bytes[..count]);
        at += count as u64;
    }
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

/// Every signal of a file, with the position that it has there.
async fn facts(
    files: &mut Files<'_>,
    path: &str,
    wanted: &str,
    first: u32,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let mut file = files.open(path_of(path)?).await?;
    if kind(files, &mut file).await? == Kind::Remote {
        tell.fact(Found::Revision(revision(files, &mut file).await?)).await;
    }
    let (mut from, mut position, mut told) = (Some(Place::START), 0, 0);
    while let Some(place) = from {
        let Some(entry) = next(files, &mut file, place, held.room()).await? else { break };
        (from, position) = (entry.next, position + 1);
        if position < first || !wanted.is_empty() && !is_same_name(entry.name.as_str(), wanted) {
            continue;
        }
        let (known, raw) = match entry.kept.ok().and_then(|kept| kept.signal(held)) {
            Some(Signal::Known(message)) => (Some(message), None),
            Some(Signal::Raw(raw)) => (raw.message(), Some((raw.carrier().frequency, raw.lengths().len()))),
            None => (None, None),
        };
        let row = row(position as usize, known, raw, entry.name.as_str());
        told += row.as_str().len() + 1;
        if told > ROWS {
            tell.fact(Found::More(position)).await;
            break;
        }
        tell.fact(Found::Row(row)).await;
    }
    Ok(())
}

/// Whether a button other than this one has the name.
async fn is_taken(files: &mut Files<'_>, path: &str, at: usize, wanted: &str) -> Result<bool> {
    let mut file = files.open(path_of(path)?).await?;
    let mut place = 0;
    let see = |part: Part<'_>| {
        let Some(name) = name(&part) else { return ControlFlow::Continue(()) };
        place += 1;
        if place - 1 != at && is_same_name(name, wanted) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    Ok(files.read_text(&mut file, Place::START, see).await?.is_break())
}

async fn change<'f>(
    files: &'f mut Files<'_>,
    path: &str,
    edit: &Edit,
    wanted: Option<u32>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>> {
    if let Some(wanted @ 1..) = wanted {
        let mut file = files.open(path_of(path)?).await?;
        if revision(files, &mut file).await? != wanted {
            return Err(Reason::Changed.into());
        }
    }
    let which = match edit {
        Edit::Insert { name, is_numbered, signal, at } => {
            return insert(files, path, (name, *is_numbered), signal, *at, held, tell).await;
        }
        Edit::Recognize { which } => which.as_ref(),
        Edit::Replace { which, .. }
        | Edit::Rename { which, .. }
        | Edit::Delete { which }
        | Edit::Move { which, .. }
        | Edit::Carrier { which, .. } => Some(which),
    };
    let at = match which {
        Some(Which::At(at)) => *at,
        Some(Which::Named(name)) => named(files, path, name.as_str(), held).await?.0,
        None => return recognize(files, path, None, held).await,
    };
    let change = match edit {
        Edit::Insert { .. } | Edit::Recognize { .. } => return recognize(files, path, Some(at), held).await,
        Edit::Replace { signal, .. } => {
            return replace(files, path, at, given(signal, held).ok_or(Reason::Gone)?).await;
        }
        Edit::Rename { name, .. } => {
            if is_taken(files, path, at, name.as_str()).await? {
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

/// A new button, in a new remote when there is none.
async fn insert<'f>(
    files: &'f mut Files<'_>,
    path: &str,
    (name, is_numbered): (&Line, bool),
    signal: &Given,
    at: usize,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>> {
    let mut file = match files.open(path_of(path)?).await {
        Err(Error::NotFound) => {
            tell.fact(Found::Added { name: name.clone(), position: 1 }).await;
            let signal = given(signal, held).ok_or(Reason::Gone)?;
            let mut saving = files.save(path_of(path)?).await?;
            saving.write_text(header(KINDS[0].name, 1)).await?;
            saving.write_text(signal.lines(name.as_str())).await?;
            return Ok(saving);
        }
        file => file?,
    };
    let mut free = name.clone();
    for number in 2.. {
        if !is_taken(files, path, usize::MAX, free.as_str()).await? {
            break;
        }
        if !is_numbered {
            return Err(Reason::Taken.into());
        }
        free = numbered(name, number);
    }
    let signal = given(signal, held).ok_or(Reason::Gone)?;
    let editor = scan(files, &mut file, Change::Insert { at, name: free.as_str(), signal }).await?;
    tell.fact(Found::Added { name: free.clone(), position: at.min(editor.count()) as u32 + 1 }).await;
    let mut pieces = editor.pieces().ok_or(Reason::Gone)?;
    let mut saving = files.save(path_of(path)?).await?;
    saving.write_pieces(&mut file, &mut pieces).await?;
    Ok(saving)
}

/// Writes the recordings that are nothing but a message of a protocol as that message: this one, or all.
async fn recognize<'f>(
    files: &'f mut Files<'_>,
    path: &str,
    only: Option<usize>,
    held: &mut Held,
) -> Result<Saving<'f>> {
    let mut file = files.open(path_of(path)?).await?;
    kind(files, &mut file).await?;
    let size = files.stat(path_of(path)?).await?.size;
    let mut saving = files.save(path_of(path)?).await?;
    let (mut from, mut copied) = (Some(Place::START), 0);
    for at in 0.. {
        let Some(place) = from else { break };
        let mut reading = Reading::new(held.room());
        let next = saving.read_text(&mut file, place, |part| reading.see(&part)).await?.break_value();
        let Some(entry) = reading.finish(next) else { break };
        from = entry.next;
        if only.is_none_or(|only| only == at)
            && let Ok(kept) = entry.kept
            && let Some(Signal::Raw(raw)) = kept.signal(held)
            && let Some(message) = raw.only_message()
        {
            let start = u64::from(entry.place.offset + entry.named);
            saving.copy(&mut file, copied..start).await?;
            // The name is there.
            saving.write_text(Signal::Known(message).lines("").into_iter().skip(2)).await?;
            copied = entry.end.into();
        }
    }
    saving.copy(&mut file, copied..size).await?;
    Ok(saving)
}
