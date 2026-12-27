// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_files::{Place, header};
use oxiflipper_infrared::{Edit as Change, File as Kind, KINDS, SILENCE, Signal};
use oxiflipper_ports::{Ear, Files, Folder, Heard as Came, Listening, Saving, Stop};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::Ending;

use super::{
    Entry, FNV, Failure, OTHER, Ports, Reading, Result, digest_all,
    editing::{change, is_taken},
    ending, given, kind, named, next, numbered, path_of, replace,
    saving::remotes,
    scan,
};
use crate::{
    Found, HearAs, Hearing, Held, Reason,
    keys::Heard,
    work::{Edit, Given, Piece, ROWS, Which, Work, row},
};

/// Where the libraries are that come with the firmware.
const PACKS: Folder = Folder::new("infrared/assets");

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
        Work::Packs => stop.race(|| remotes(&mut files, PACKS, tell)).await,
        Work::Follow { hear_as } => stop.race(|| follow(ports.ear, *hear_as, held, tell)).await,
        Work::Decode { from, to } => {
            let to = to.as_ref().map(Line::as_str);
            match stop.race(|| decode(&mut files, from.as_str(), to, held, tell)).await {
                // What came before a signal that is none is worth having.
                Ok(Ok((Some(saving), end))) => Ok(saving.finish().await.map_err(Failure::from).and(end)),
                other => other.map(|decoded| decoded.and_then(|(_, end)| end)),
            }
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
        Edit::Replace { signal, .. } => replace(files, path, at, given(signal, held).ok_or(Reason::Gone)?).await,
        _ => change(files, path, at, edit, held).await,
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

async fn follow(ear: &mut dyn Ear, hear_as: HearAs, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut listening = Listening::new(ear, SILENCE);
    let mut hearing = Hearing::new(hear_as);
    let mut pulses = [Pulse::low(0); 32];
    held.clear();
    loop {
        match listening.hear(&mut pulses).await {
            Came::Pulses(count) => {
                for pulse in pulses.iter().take(count) {
                    pass_on(hearing.hear(*pulse, held), held, tell).await;
                }
            }
            Came::Silence => pass_on(hearing.silence(held), held, tell).await,
            Came::Lost => tell.fact(hearing.lost()).await,
        }
    }
}

async fn pass_on(found: Option<Found>, held: &mut Held, tell: &Tell<'_, Found>) {
    match found {
        Some(Found::Heard(heard @ Heard::Recorded { .. })) => {
            if let Some(Signal::Raw(raw)) = held.signal(heard) {
                for piece in Piece::all(raw.lengths()) {
                    tell.fact(Found::Lengths(piece)).await;
                }
            }
            held.clear();
        }
        Some(found) => tell.fact(found).await,
        None => {}
    }
}

/// Says what the recordings of a file are, and gives the file with all of it, not finished yet. A signal that is none ends
/// it, and is the other thing that this gives.
async fn decode<'f>(
    files: &'f mut Files<'_>,
    from: &str,
    to: Option<&str>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(Option<Saving<'f>>, Result<()>)> {
    let mut file = files.open(path_of(from)?).await?;
    let kind = kind(files, &mut file).await?;
    tell.fact(Found::Opened).await;
    let mut place = Some(Place::START);
    let Some(to) = to else {
        tell.fact(Found::Ready).await;
        while let Some(at) = place {
            let Some(entry) = next(files, &mut file, at, held.room()).await? else { break };
            place = entry.next;
            say_what_it_is(entry, held, None, tell).await?;
        }
        return Ok((None, Ok(())));
    };
    let mut saving = files.save(path_of(to)?).await?;
    saving.write_text(header(KINDS[usize::from(kind == Kind::Library)].name, 1)).await?;
    tell.fact(Found::Ready).await;
    while let Some(at) = place {
        let mut reading = Reading::new(held.room());
        let after = saving.read_text(&mut file, at, |part| reading.see(&part)).await?.break_value();
        let Some(entry) = reading.finish(after) else { break };
        place = entry.next;
        match say_what_it_is(entry, held, Some(&mut saving), tell).await {
            Ok(()) => {}
            Err(broken @ Failure::Trouble(_)) => return Ok((Some(saving), Err(broken))),
            Err(other) => return Err(other),
        }
    }
    Ok((Some(saving), Ok(())))
}

async fn say_what_it_is(
    entry: Entry,
    held: &Held,
    mut to: Option<&mut Saving<'_>>,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let Entry { name, kept, .. } = entry;
    let mut keep = async |signal: Signal<'_>| {
        let Some(to) = &mut to else { return Ok(()) };
        let written = to.write_text(signal.lines(name.as_str())).await;
        if written.is_err() {
            tell.fact(Found::Unsaved(name.clone())).await;
        }
        written.map_err(Failure::from)
    };
    let raw = match kept?.signal(held).ok_or(Reason::Damaged)? {
        Signal::Raw(raw) => raw,
        known @ Signal::Known(_) => {
            keep(known).await?;
            tell.fact(Found::Known).await;
            return Ok(());
        }
    };
    tell.fact(Found::Recording { name: name.clone(), lengths: raw.lengths().len() as u16 }).await;
    let mut is_known = false;
    for found in raw.messages() {
        is_known = true;
        if found.is_repeat {
            tell.fact(Found::Again(found.message)).await;
        } else {
            tell.fact(Found::Heard(Heard::Known(found.message))).await;
            keep(Signal::Known(found.message)).await?;
        }
    }
    if is_known { Ok(()) } else { keep(Signal::Raw(raw)).await }
}
