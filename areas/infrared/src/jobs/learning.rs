// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_files::{Line as Written, Part, Place, header};
use oxiflipper_infrared::{File as Kind, KINDS, Message, SILENCE, name};
use oxiflipper_ports::{Clock, Ear, Files, Heard as Came, Listening, Saving, Stop};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::File;
use oxiflipper_ui::{Choice, Ending};

use super::{
    DRAFT, Entry, FNV, Failure, Kept, OTHER, Ports, Result, digest, ending, go_out, is_free, kind, library::Shelf,
    next, numbered, open_draft, path_of, recorded, remotes, replace,
};
use crate::{
    ASSETS, Found, HearAs, Hearing, Held, Reason,
    button::Kind as Of,
    held::{Lines, OnCard},
    keys::{Heard, Learned, Purpose},
    light::Unlit,
    screen::{LIBRARIES, Library},
    work::{To, What, Work},
};

const KIND: &str = "Kind: ";
const FOR: &str = "For: ";

/// Does a work of the part that learns to its end, or until it is told to stop.
pub async fn run_learning(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Ports { mut files, ear, out, pins, clock } = ports;
    let result = match work {
        Work::Name { kind, message } => stop.race(|| name_of(&mut files, *kind, message, tell)).await,
        Work::Draft { session } => stop.race(|| draft(&mut files, *session, held, tell)).await,
        Work::Learn { hear_as, session, most, learned, path } => {
            held.begin(*session);
            let is_new = match learned {
                Some(learned) => keep(&mut files, learned, path.as_str(), held, stop).await,
                None => false,
            };
            stop.race(|| learn(ear, *hear_as, *most, is_new.then_some(clock), held, tell)).await
        }
        Work::Send { what: What::Learned(heard), how, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                let is_toggled = held.toggle();
                let send = async || {
                    let signal = recorded(&mut files, *heard, held).await?;
                    go_out(unlit, &signal, *how, is_toggled, stop, tell).await
                };
                stop.race(send).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        Work::Remotes => stop.race(|| remotes(&mut files, tell)).await,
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
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// A library that is not there, or that has no index, says nothing.
async fn name_of(files: &mut Files<'_>, kind: Of, message: &Message, tell: &Tell<'_, Found>) -> Result<()> {
    let is_like = |library: &&Library| library.kind == kind && kind != Of::Any;
    let others = LIBRARIES.iter().filter(|library| !is_like(library));
    for library in LIBRARIES.iter().filter(is_like).chain(others) {
        let path = Line::from_format(format_args!("{ASSETS}{}", library.file));
        let Some(mut shelf) = Shelf::any(files, path.as_str(), None).await else { continue };
        if let Some(group) = shelf.code(files, message).await {
            tell.fact(Found::Name(Line::of(group.name()))).await;
            break;
        }
    }
    Ok(())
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

/// Puts what was learned so far on the card, and says whether that took any time. Without a card it is only in memory.
async fn keep(files: &mut Files<'_>, learned: &Learned, path: &str, held: &mut Held, stop: &Stop) -> bool {
    let digest = learned.all().fold(digest(FNV, path.as_bytes()), |all, (slot, heard)| {
        let all = digest(all, learned.name(slot).as_str().as_bytes());
        match heard {
            Heard::Known(message) => {
                let all = digest(all, message.protocol().name().as_bytes());
                [message.address(), message.command()].iter().fold(all, |all, part| digest(all, &part.to_le_bytes()))
            }
            Heard::Recorded { at, .. } => digest(all, &[b'#', at]),
        }
    });
    if held.on_card().is_there && held.on_card().digest == digest {
        return false;
    }
    let mut there = OnCard { is_there: true, size: 0, digest, places: OnCard::NOTHING.places };
    let written = stop.race(|| write_draft(files, learned, path, held, &mut there)).await;
    if let Ok(Ok(saving)) = written {
        there.size = saving.size();
        if saving.finish().await.is_ok() {
            held.is_on_card(there);
        }
    }
    true
}

async fn write_draft<'f>(
    files: &'f mut Files<'_>,
    learned: &Learned,
    path: &str,
    held: &Held,
    there: &mut OnCard,
) -> Result<Saving<'f>> {
    let mut old = from_draft(files, learned, held).await?;
    let mut saving = files.save(path_of(DRAFT)?).await?;
    saving.write_text(header(KINDS[0].name, 1)).await?;
    saving
        .write_text([Written::Comment(Line::from_format(format_args!("{KIND}{}", learned.kind().key())).as_str())])
        .await?;
    if !path.is_empty() {
        saving.write_text([Written::Comment(Line::from_format(format_args!("{FOR}{path}")).as_str())]).await?;
    }
    for (slot, heard) in learned.all() {
        let lines = add_one(&mut saving, learned.name(slot).as_str(), heard, held, &mut old).await?;
        if let Heard::Recorded { at, .. } = heard {
            there.places[usize::from(at)] = lines;
        }
    }
    Ok(saving)
}

/// The file with those that are only on the card, when there are any.
async fn from_draft(files: &mut Files<'_>, learned: &Learned, held: &Held) -> Result<Option<File>> {
    if learned.all().all(|(_, heard)| held.signal(heard).is_some()) {
        return Ok(None);
    }
    open_draft(files, held).await.map(Some)
}

/// Writes one that was learned with this name, from memory or from the draft, and says where it is.
async fn add_one(
    saving: &mut Saving<'_>,
    name: &str,
    heard: Heard,
    held: &Held,
    old: &mut Option<File>,
) -> Result<Lines> {
    match held.signal(heard) {
        Some(signal) => {
            let [comment, name, rest @ ..] = signal.lines(name);
            saving.write_text([comment]).await?;
            let start = saving.size() as u32;
            saving.write_text([name]).await?;
            let named = (saving.size() as u32 - start) as u8;
            saving.write_text(rest).await?;
            Ok(Lines { start, end: saving.size() as u32, name: named })
        }
        None => {
            let (Heard::Recorded { at, .. }, Some(old)) = (heard, old) else { return Err(Reason::Gone.into()) };
            let place = held
                .on_card()
                .places
                .get(usize::from(at))
                .copied()
                .filter(|place| place.end > 0)
                .ok_or(Reason::Gone)?;
            saving.write_text([Written::Comment("")]).await?;
            let start = saving.size() as u32;
            saving.write_text([Written::Field("name", oxiflipper_files::Data::Text(name))]).await?;
            let named = (saving.size() as u32 - start) as u8;
            saving.copy(old, u64::from(place.start + u32::from(place.name))..place.end.into()).await?;
            Ok(Lines { start, end: saving.size() as u32, name: named })
        }
    }
}

impl Entry {
    const fn lines(&self) -> Lines {
        Lines { start: self.place.offset, end: self.end, name: self.named as u8 }
    }
}

/// `clock` is there when something was heard a moment ago. A person holds a button for a while, and what is left of that
/// began before anybody listened.
async fn learn(
    ear: &mut dyn Ear,
    hear_as: HearAs,
    most: Option<u8>,
    clock: Option<&dyn Clock>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let mut all: [Option<Heard>; Learned::MOST] = [None; Learned::MOST];
    let mut is_last = |found: &Found| {
        let (Some(most), Found::Heard(heard)) = (most, found) else { return false };
        let new = if all.contains(&Some(*heard)) { None } else { all.iter_mut().find(|one| one.is_none()) };
        if let Some(new) = new {
            *new = Some(*heard);
        }
        all.iter().flatten().count() >= usize::from(most)
    };
    let mut listening = Listening::new(ear, SILENCE);
    let mut hearing = Hearing::new(hear_as);
    let mut pulses = [Pulse::low(0); 32];
    let mut quiet_at = clock.map(|clock| (clock, clock.now() + u64::from(SILENCE / 1000)));
    loop {
        let came = listening.hear(&mut pulses).await;
        if let (Some((clock, moment)), Came::Pulses(_)) = (quiet_at.take(), came)
            && clock.now() < moment
        {
            hearing.skip();
        }
        match came {
            Came::Pulses(count) => {
                for pulse in pulses.iter().take(count) {
                    if let Some(found) = hearing.hear(*pulse, held) {
                        let is_last = is_last(&found);
                        tell.fact(found).await;
                        if is_last {
                            return Ok(());
                        }
                    }
                }
            }
            Came::Silence => {
                if let Some(found) = hearing.silence(held) {
                    let is_last = is_last(&found);
                    tell.fact(found).await;
                    if is_last {
                        return Ok(());
                    }
                }
            }
            Came::Lost => tell.fact(hearing.lost()).await,
        }
    }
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
