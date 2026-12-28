// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Part, Place};
use oxiflipper_infrared::{File as Kind, model};
use oxiflipper_ports::{Files, Stop};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::Ending;

use super::{
    FNV, Failure, OTHER, Ports, Result, buttons, digest, ending, go_out, kind,
    library::{Shelf, Signals},
    next, path_of, play,
};
use crate::{
    ASSETS, Found, Held, Reason,
    button::Button,
    keys::MOST,
    light::Unlit,
    screen::LIBRARIES,
    work::{How, ROWS, What, Work},
};

/// From the start of one signal of a library to the start of the next, in milliseconds. It is time for the person to see
/// what happened.
const EACH: u64 = 100;

/// Does a work of the part with the libraries to its end, or until it is told to stop.
pub async fn run_universal(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Ports { mut files, out, pins, clock, .. } = ports;
    let result = match work {
        Work::Library { path } => stop.race(|| open(&mut files, path.as_str(), held, tell)).await,
        Work::Libraries { from } => stop.race(|| libraries(&mut files, *from, held, tell)).await,
        Work::Send { what: What::Numbered { path, name, number }, how, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                let signals = Signals::new(path.as_str(), name.as_str(), *number);
                stop.race(|| send(&mut files, unlit, signals, *how, held, stop, tell)).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        Work::Try { path, name, number, to, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                let signals = Signals::new(path.as_str(), name.as_str(), *number);
                stop.race(|| go_through(&mut files, unlit, signals, *to, held, stop, tell)).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        _ => return OTHER,
    };
    ending(result, tell).await
}

pub(super) async fn open(files: &mut Files<'_>, path: &str, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut file = files.open(path_of(path)?).await?;
    if kind(files, &mut file).await? == Kind::Remote {
        return buttons(files, &mut file, held, tell).await;
    }
    let give = async |name: &str, count| tell.fact(Found::Group { name: Line::of(name), count }).await;
    groups(files, &mut file, path, held, give).await
}

/// Gives the different names of a library, with how many signals each one has. Those of the device are in the order that
/// people look for them, and others in that of the file.
async fn groups(
    files: &mut Files<'_>,
    file: &mut File,
    path: &str,
    held: &mut Held,
    mut give: impl AsyncFnMut(&str, u32),
) -> Result<()> {
    let is_ours = path.starts_with(ASSETS);
    if let Some(mut shelf) = Shelf::of(files, path).await
        && listed(files, &mut shelf, is_ours, &mut give).await.is_some()
    {
        return Ok(());
    }
    count(files, file, is_ours, held, &mut give).await
}

/// All libraries that are there, from this one on, for as long as they go in one answer. Each goes in whole.
async fn libraries(files: &mut Files<'_>, from: u32, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut told = 0;
    for (number, library) in (1..).zip(&LIBRARIES).skip_while(|(number, _)| *number < from) {
        let path = Line::from_format(format_args!("{ASSETS}{}", library.file));
        let mut file = match files.open(path_of(path.as_str())?).await {
            Err(Error::NotFound) => continue,
            file => file?,
        };
        // What a person put in its place can have more names than fit.
        let mut rows = Text::<ROWS>::from_format(format_args!("{} {}\n", path.as_str(), library.words.0));
        let give = async |name: &str, count: u32| {
            let row = Line::from_format(format_args!("{count} {name}\n"));
            if rows.as_str().len() + row.as_str().len() <= ROWS {
                rows = Text::from_format(format_args!("{}{}", rows.as_str(), row.as_str()));
            }
        };
        groups(files, &mut file, path.as_str(), held, give).await?;
        told += rows.as_str().len();
        if told > ROWS {
            tell.fact(Found::More(number)).await;
            break;
        }
        for row in rows.as_str().lines() {
            tell.fact(Found::Row(Line::of(row))).await;
        }
    }
    Ok(())
}

/// When the turn of a name of a library is.
fn turn(name: &str, is_ours: bool) -> u32 {
    Button::named(name).filter(|_| is_ours).map_or(Button::ALL.len() as u32, |button| button as u32)
}

/// The names of a library as its index has them, in the same order as [`count`].
async fn listed(
    files: &mut Files<'_>,
    shelf: &mut Shelf,
    is_ours: bool,
    give: &mut impl AsyncFnMut(&str, u32),
) -> Option<()> {
    let mut turns = [u32::MAX; MOST];
    let turns = turns.get_mut(..shelf.index.names.into())?;
    for (at, own) in (0..).zip(turns.iter_mut()) {
        *own = turn(shelf.group(files, at).await?.name(), is_ours);
    }
    // Before the first one is told, because nobody can take that back.
    for _ in 0..turns.len() {
        let (at, next) = (0..).zip(turns.iter_mut()).min_by_key(|(_, turn)| **turn)?;
        *next = u32::MAX;
        let group = shelf.group(files, at).await?;
        give(group.name(), group.count).await;
    }
    Some(())
}

/// The same without an index, by reading all of it.
async fn count(
    files: &mut Files<'_>,
    file: &mut File,
    is_ours: bool,
    held: &mut Held,
    give: &mut impl AsyncFnMut(&str, u32),
) -> Result<()> {
    /// The name, how many, where the first one is, the last one, and when its turn is.
    const WIDTH: usize = 6;
    const TOLD: u32 = u32::MAX;

    let (all, _) = held.room().as_chunks_mut::<WIDTH>();
    let all = &mut all[..MOST];
    let mut groups = 0;
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let Some(entry) = next(files, file, place, &mut []).await? else { break };
        from = entry.next;
        let own = entry.name.as_str().bytes().fold(FNV, |own, byte| digest(own, &[byte.to_ascii_lowercase()]));
        match all[..groups].iter_mut().find(|[other, ..]| *other == own) {
            // Two that are equal, one after the other, are one that goes out twice.
            Some([_, _, _, _, last, _]) if *last == entry.digest => {}
            Some([_, count, _, _, last, _]) => (*count, *last) = (*count + 1, entry.digest),
            None => {
                let Some(new) = all.get_mut(groups) else { continue };
                let turn = turn(entry.name.as_str(), is_ours);
                *new = [own, 1, entry.place.offset, entry.place.line, entry.digest, turn];
                groups += 1;
            }
        }
    }
    for _ in 0..groups {
        let first = all[..groups].iter_mut().min_by_key(|[.., turn]| *turn);
        let Some([_, count, offset, line, _, turn]) = first else { break };
        *turn = TOLD;
        let (count, place) = (*count, Place { offset: *offset, line: *line });
        if let Some(entry) = next(files, file, place, &mut []).await? {
            give(entry.name.as_str(), count).await;
        }
    }
    Ok(())
}

/// One of them, which may be the one that worked.
#[allow(clippy::too_many_arguments, reason = "each is a thing of its own")]
async fn send(
    files: &mut Files<'_>,
    unlit: Unlit<'_>,
    mut signals: Signals<'_>,
    how: How,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let is_toggled = held.toggle();
    let mut file = files.open(path_of(signals.path)?).await?;
    let (entry, _) = signals.next(files, &mut file, held.room()).await?.ok_or(Reason::Gone)?;
    let signal = entry.kept?.signal(held).ok_or(Reason::Gone)?;
    go_out(unlit, &signal, how, is_toggled, stop, tell).await
}

/// What the comment at this place says. Empty when there is none.
async fn model_at(files: &mut Files<'_>, file: &mut File, at: u32) -> Result<Line> {
    if at == 0 {
        return Ok(Line::default());
    }
    let see = |part: Part<'_>| ControlFlow::Break(model(part.raw).map(Line::of));
    let said = files.read_text(file, Place { offset: at, line: 1 }, see).await?;
    Ok(said.break_value().flatten().unwrap_or_default())
}

pub(super) async fn go_through(
    files: &mut Files<'_>,
    unlit: Unlit<'_>,
    mut signals: Signals<'_>,
    to: Option<u32>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let mut file = files.open(path_of(signals.path)?).await?;
    let clock = unlit.clock;
    let mut lit = unlit.choose(tell).await?;
    let (mut is_any, mut model) = (false, 0);
    while let Some((entry, _)) = signals.next(files, &mut file, held.room()).await? {
        if to.is_some_and(|to| signals.number > to) {
            break;
        }
        let start = clock.now();
        is_any = true;
        if core::mem::replace(&mut model, signals.model) != signals.model {
            tell.fact(Found::Model(model_at(files, &mut file, signals.model).await?)).await;
        }
        tell.progress(signals.number, to.unwrap_or(0));
        let is_toggled = held.toggle();
        // One that is broken is not a reason to leave the others out.
        if let Some(signal) = entry.kept.ok().and_then(|kept| kept.signal(held)) {
            play(&mut lit.sender, &signal, is_toggled, &mut || false).await?;
        }
        if !stop.is_wanted() {
            return Err(Failure::Stopped);
        }
        clock.until(start + EACH).await;
    }
    if is_any { Ok(()) } else { Err(Reason::Gone.into()) }
}
