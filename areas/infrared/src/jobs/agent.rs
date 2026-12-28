// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_files::{Place, header};
use oxiflipper_infrared::{Edit as Change, File as Kind, KINDS, Signal};
use oxiflipper_ports::{Files, Saving, Stop};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::Ending;

use super::{
    FNV, Failure, OTHER, Ports, Reading, Result, digest_all,
    editing::{change, is_taken},
    ending, given, kind, named, next, numbered, path_of, replace, scan,
};
use crate::{
    Found, Held, Reason,
    work::{Edit, Given, ROWS, Which, Work, row},
};

/// Does a work that only a program asks for to its end, or until it is told to stop.
pub async fn run_agent(work: &Work, ports: Ports<'_>, held: &mut Held, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let mut files = ports.files;
    let result = match work {
        Work::List { path, name, from } => {
            stop.race(|| facts(&mut files, path.as_str(), name.as_str(), *from, held, tell)).await
        }
        Work::Edit { path, edit, revision: Some(revision) } => {
            let path = path.as_str();
            let saved = match stop.race(|| edited(&mut files, path, edit, *revision, held, tell)).await {
                Ok(Ok(saving)) => Ok(saving.finish().await.map_err(Failure::from)),
                other => other.map(|saving| saving.map(drop)),
            };
            if matches!(saved, Ok(Ok(()))) && !matches!(edit, Edit::Insert { .. }) {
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

async fn edited<'f>(
    files: &'f mut Files<'_>,
    path: &str,
    edit: &Edit,
    wanted: u32,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>> {
    if wanted > 0 {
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
    match edit {
        Edit::Insert { .. } | Edit::Recognize { .. } => recognize(files, path, Some(at), held).await,
        Edit::Replace { signal, .. } => {
            let signal = given(files, signal, held).await?;
            replace(files, path, at, signal).await
        }
        _ => change(files, path, at, edit, held, tell).await,
    }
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
            let signal = given(files, signal, held).await?;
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
        free = numbered(name, number);
    }
    if !is_numbered && free != *name {
        tell.fact(Found::Free(free)).await;
        return Err(Reason::Taken.into());
    }
    let signal = given(files, signal, held).await?;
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
