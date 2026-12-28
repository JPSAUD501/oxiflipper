// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_files::{Part, Place, header};
use oxiflipper_infrared::{File as Kind, KINDS, name};
use oxiflipper_ports::{Files, Folder, Listed, Saving, Stop};
use oxiflipper_storage::{Error, File, Place as Entries};
use oxiflipper_ui::{Choice, Ending, first_free};

use super::{
    DRAFT, Entry, FNV, Failure, Kept, OTHER, Ports, Result, SAVED, digest, ending, kind,
    learning::{FOR, KIND, add_one, from_draft},
    library::Signals,
    next, numbered, path_of, recorded, replace,
};
use crate::{
    FOLDER, Found, Held, REMOTE, Reason,
    button::Kind as Of,
    held::{Lines, OnCard},
    keys::{Heard, Learned, MOST, Purpose},
    work::{To, Work},
};

/// Does a work of the part that saves to its end, or until it is told to stop.
pub async fn run_saving(work: &Work, ports: Ports<'_>, held: &mut Held, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let Ports { mut files, clock, .. } = ports;
    let result = match work {
        Work::Draft { session } => stop.race(|| draft(&mut files, *session, held, tell)).await,
        Work::Names { word, names } => {
            let made = names.name(word.as_str(), clock.date(), clock.now());
            stop.race(|| names_for_new(&mut files, &made, tell)).await
        }
        // From the moment that all of it is written it can be there, so this gets to its end and says which it is.
        Work::Save { to, learned } => {
            let saved = match stop.race(|| save(&mut files, to, learned, held, tell)).await {
                Ok(Ok(Some(saving))) => Ok(saving.finish().await.map(|()| true).map_err(Failure::from)),
                other => other.map(|saving| saving.map(|_| false)),
            };
            if let (Ok(Ok(true)), true, Ok(draft)) = (&saved, held.on_card().is_there, path_of(DRAFT)) {
                // It is a remote now. When this does not work it is still offered, and nothing is lost.
                let _ = files.delete(draft).await;
            }
            saved.map(|saved| saved.map(drop))
        }
        Work::Collect { path, name, number, to } => {
            let signals = Signals::new(path.as_str(), name.as_str(), *number);
            match stop.race(|| collect(&mut files, signals, to, held, tell)).await {
                Ok(Ok(Some(saving))) => Ok(saving.finish().await.map_err(Failure::from)),
                other => other.map(|saving| saving.map(drop)),
            }
        }
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// Reads what was learned and not saved. The lengths stay on the card.
async fn draft(files: &mut Files<'_>, session: u8, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    held.begin(session);
    held.room();
    let mut file = files.open(path_of(DRAFT)?).await?;
    kind(files, &mut file).await?;
    let (mut of, mut to) = (Of::Any, None);
    let see = |part: Part<'_>| {
        if name(&part).is_some() {
            return ControlFlow::Break(());
        }
        let said = str::from_utf8(part.raw).ok().and_then(|line| line.strip_prefix("# ")).map(str::trim_ascii_end);
        if let Some(key) = said.and_then(|said| said.strip_prefix(KIND)) {
            of = Of::ALL.iter().copied().find(|kind| kind.key() == key).unwrap_or(of);
        }
        to = said.and_then(|said| said.strip_prefix(FOR)).and_then(Line::whole).or(to.take());
        ControlFlow::Continue(())
    };
    files.read_text(&mut file, Place::START, see).await?.is_break();
    tell.fact(Found::Kind(of)).await;
    // Without its remote, it is one of its own.
    if let Some(to) = to
        && let Ok(mut remote) = files.open(path_of(to.as_str())?).await
    {
        tell.fact(Found::For(to)).await;
        let mut from = Some(Place::START);
        while let Some(place) = from {
            let Some(entry) = next(files, &mut remote, place, &mut []).await? else { break };
            from = entry.next;
            tell.fact(Found::Has(entry.name)).await;
        }
    }

    let mut from = Some(Place::START);
    let mut is_any = false;
    while let Some(place) = from {
        let Some(entry) = next(files, &mut file, place, held.rest()).await? else { break };
        from = entry.next;
        let heard = match entry.kept {
            Ok(Kept::Known(message)) => Some(Heard::Known(message)),
            Ok(Kept::Raw(_, count)) => held.keep_on_card(entry.lines(), count),
            Err(_) => None,
        };
        if let Some(heard) = heard {
            is_any = true;
            tell.fact(Found::Kept { name: entry.name, heard }).await;
        }
    }
    if !is_any {
        return Err(Reason::Gone.into());
    }
    let size = files.stat(path_of(DRAFT)?).await?.size;
    held.is_on_card(OnCard { is_there: true, size, digest: 0, places: held.on_card().places });
    Ok(())
}

impl Entry {
    const fn lines(&self) -> Lines {
        Lines { start: self.place.offset, end: self.end, name: self.named as u8 }
    }
}

pub(super) async fn remotes(files: &mut Files<'_>, folder: Folder, tell: &Tell<'_, Found>) -> Result<()> {
    let mut from = Entries::default();
    loop {
        let mut found = None;
        let see = |listed: Listed<'_>| {
            if found.is_some() {
                return ControlFlow::Break(());
            }
            let stem = listed.name.len().checked_sub(REMOTE.len()).and_then(|at| listed.name.split_at_checked(at));
            if let Some((stem, end)) = stem
                && end.eq_ignore_ascii_case(REMOTE)
                && !listed.is_cut
            {
                found = Some(Line::of(stem));
            }
            ControlFlow::Continue(())
        };
        let next = match files.list(folder.itself(), from, see).await {
            // Nobody put one there yet.
            Err(Error::NotFound) => return Ok(()),
            next => next?,
        };
        if let Some(name) = found {
            tell.fact(Found::Remote(name)).await;
        }
        match next {
            Some(place) => from = place,
            None => return Ok(()),
        }
    }
}

/// The name in this path, or the first one like it that no other file has.
pub(super) async fn free_like(files: &mut Files<'_>, path: &str) -> Result<Line> {
    let is_there = async |path: &str| match files.stat(path_of(path)?).await {
        Ok(_) => Ok::<_, Failure>(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error.into()),
    };
    let free = first_free(path, is_there).await?.ok_or(Reason::Taken)?;
    Ok(Line::of(stem_of(free.as_str())))
}

/// Without its folder and its type.
fn stem_of(path: &str) -> &str {
    let file = path.rsplit_once('/').map_or(path, |(_, file)| file);
    file.strip_suffix(REMOTE).unwrap_or(file)
}

/// Makes the name of a new remote a free one, and says which names are taken.
async fn names_for_new(files: &mut Files<'_>, made: &Line, tell: &Tell<'_, Found>) -> Result<()> {
    let wanted = Line::from_format(format_args!("{FOLDER}/{}{REMOTE}", made.as_str()));
    tell.fact(Found::Made(free_like(files, wanted.as_str()).await?)).await;
    remotes(files, SAVED, tell).await
}

/// Whether nothing has this path. If something does, the free name that is most like it is told.
async fn is_free(files: &mut Files<'_>, path: &str, tell: &Tell<'_, Found>) -> Result<bool> {
    let free = free_like(files, path).await?;
    let is_free = free.as_str() == stem_of(path);
    if !is_free {
        tell.fact(Found::Free(free)).await;
    }
    Ok(is_free)
}

/// Writes all of what was learned. It is not there until it is finished. There is nothing to finish when the name is
/// taken.
async fn save<'f>(
    files: &'f mut Files<'_>,
    to: &To,
    learned: &Learned,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<Saving<'f>>> {
    let (To::New(path) | To::Path(path)) = to;
    let path = path.as_str();
    if let To::New(_) = to {
        if !is_free(files, path, tell).await? {
            return Ok(None);
        }
        let mut old = from_draft(files, learned, held).await?;
        let mut saving = files.save(path_of(path)?).await?;
        saving.write_text(header(KINDS[0].name, 1)).await?;
        add(&mut saving, learned, held, &mut old, &[1; Learned::MOST]).await?;
        return Ok(Some(saving));
    }
    if let Purpose::Replace(at) = learned.purpose() {
        let (_, heard) = learned.all().next().ok_or(Reason::Gone)?;
        let signal = recorded(files, heard, held).await?;
        return replace(files, path, at, signal).await.map(Some);
    }
    let mut file = files.open(path_of(path)?).await?;
    if kind(files, &mut file).await? != Kind::Remote {
        return Err(Reason::NotInfrared.into());
    }
    let numbers = numbers(files, &mut file, learned).await?;
    let size = files.stat(path_of(path)?).await?.size;
    let mut last = *b"\n";
    files.read(&mut file, size.saturating_sub(1), &mut last).await?;
    let mut old = from_draft(files, learned, held).await?;
    let mut saving = files.save(path_of(path)?).await?;
    saving.copy(&mut file, 0..size).await?;
    if last != *b"\n" {
        saving.write(b"\n").await?;
    }
    add(&mut saving, learned, held, &mut old, &numbers).await?;
    Ok(Some(saving))
}

/// What to number each new button with, so that no two of a remote have the same name.
async fn numbers(files: &mut Files<'_>, file: &mut File, learned: &Learned) -> Result<[u32; Learned::MOST]> {
    let mut numbers = [1; Learned::MOST];
    loop {
        let mut taken = [false; Learned::MOST];
        let see = |part: Part<'_>| {
            if let Some(there) = name(&part) {
                for ((slot, _), (number, is_taken)) in learned.all().zip(numbers.iter().zip(&mut taken)) {
                    *is_taken |= is_same_name(numbered(&learned.name(slot), *number).as_str(), there);
                }
            }
            ControlFlow::<()>::Continue(())
        };
        files.read_text(file, Place::START, see).await?.is_break();
        if taken == [false; Learned::MOST] {
            return Ok(numbers);
        }
        numbers.iter_mut().zip(taken).for_each(|(number, is_taken)| *number += u32::from(is_taken));
    }
}

async fn add(
    saving: &mut Saving<'_>,
    learned: &Learned,
    held: &Held,
    old: &mut Option<File>,
    numbers: &[u32; Learned::MOST],
) -> Result<()> {
    for ((slot, heard), number) in learned.all().zip(numbers) {
        add_one(saving, numbered(&learned.name(slot), *number).as_str(), heard, held, old).await?;
    }
    Ok(())
}

/// What worked goes first, and then all others of the same device: those that say the same address, or that are under
/// the same model.
async fn collect<'f>(
    files: &'f mut Files<'_>,
    mut signals: Signals<'_>,
    to: &Line,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<Saving<'f>>> {
    if !is_free(files, to.as_str(), tell).await? {
        return Ok(None);
    }
    let whose = |kept: &core::result::Result<Kept, _>| match kept {
        Ok(Kept::Known(message)) => Some((message.protocol(), message.address())),
        _ => None,
    };
    let own = |name: &Line| name.as_str().bytes().fold(FNV, |own, byte| digest(own, &[byte.to_ascii_lowercase()]));

    let mut file = files.open(path_of(signals.path)?).await?;
    let (first, _) = signals.next(files, &mut file, held.room()).await?.ok_or(Reason::Gone)?;
    let (remote, model) = (whose(&first.kept), signals.model);

    /// The name, where the signal starts and ends, and whether it has the end of its last line.
    const WIDTH: usize = 4;
    let (all, _) = held.room().as_chunks_mut::<WIDTH>();
    let all = &mut all[..MOST];
    all[0] = [own(&first.name), first.place.offset, first.end, first.is_closed.into()];
    let (mut count, mut at, mut from) = (1, 0, Some(Place::START));
    while let Some(place) = from {
        let Some(entry) = next(files, &mut file, place, &mut []).await? else { break };
        let [before, after] = entry.models;
        at = if before > 0 { before } else { at };
        let is_like = model > 0 && at == model || remote.is_some() && whose(&entry.kept) == remote;
        let own = own(&entry.name);
        if is_like
            && !all[..count].iter().any(|[other, ..]| *other == own)
            && let Some(new) = all.get_mut(count)
        {
            *new = [own, entry.place.offset, entry.end, entry.is_closed.into()];
            count += 1;
        }
        at = if after > 0 { after } else { at };
        from = entry.next;
    }

    let mut saving = files.save(path_of(to.as_str())?).await?;
    saving.write_text(header(KINDS[0].name, 1)).await?;
    for [_, start, end, is_closed] in &all[..count] {
        saving.write(b"#\n").await?;
        saving.copy(&mut file, u64::from(*start)..u64::from(*end)).await?;
        if *is_closed == 0 {
            saving.write(b"\n").await?;
        }
    }
    Ok(Some(saving))
}
