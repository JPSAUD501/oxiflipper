// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Place, header};
use oxiflipper_infrared::{File as Kind, KINDS, SILENCE, Signal};
use oxiflipper_ports::{Ear, Files, Folder, Heard as Came, Listening, Saving, Stop};
use oxiflipper_signal::Pulse;
use oxiflipper_ui::Ending;

use super::{
    Entry, Failure, OTHER, Ports, Reading, Result, ending, given, go_out, kind, library::Signals, next, path_of,
    saving, typed, universal,
};
use crate::{
    Found, HearAs, Hearing, Held, Reason,
    keys::Heard,
    light::Unlit,
    work::{Piece, What, Work},
};

const PACKS: Folder = Folder::new("infrared/assets");

/// Does a work to its end, or until it is told to stop, that a command of a terminal asks for: to hear a signal, or to send
/// one that was typed.
pub async fn run_commands(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Ports { mut files, ear, out, pins, clock } = ports;
    let result = match work {
        Work::Packs => stop.race(|| saving::remotes(&mut files, PACKS, tell)).await,
        Work::Follow { hear_as } => {
            let Some(ear) = ear else { return Ending::Stopped };
            stop.race(|| follow(ear, *hear_as, held, tell)).await
        }
        Work::Send { what, how, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                let is_toggled = held.toggle();
                let files = &mut files;
                stop.race(async || {
                    let signal = match what {
                        What::Given(signal) => given(files, signal, held).await?,
                        What::Typed(carrier, lengths) => typed(*carrier, lengths.iter(), held).ok_or(Reason::Gone)?,
                        _ => return Err(Reason::Unsaid.into()),
                    };
                    go_out(unlit, &signal, *how, is_toggled, stop, tell).await
                })
                .await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// The same for the command that goes through the remotes for many devices.
pub async fn run_universal_commands(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let Ports { mut files, out, pins, clock, .. } = ports;
    let result = match work {
        Work::Packs => stop.race(|| saving::remotes(&mut files, PACKS, tell)).await,
        Work::Library { path } => stop.race(|| universal::open(&mut files, path.as_str(), held, tell)).await,
        Work::Try { path, name, number, to, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                let signals = Signals::new(path.as_str(), name.as_str(), *number);
                stop.race(|| universal::go_through(&mut files, unlit, signals, *to, held, stop, tell)).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        _ => return OTHER,
    };
    ending(result, tell).await
}

/// And for the one that says what the signals of a file are.
pub async fn run_file_commands(
    work: &Work,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let mut files = ports.files;
    let result = match work {
        Work::Packs => stop.race(|| saving::remotes(&mut files, PACKS, tell)).await,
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
    let (mut place, mut number) = (Some(Place::START), 0);
    let Some(to) = to else {
        tell.fact(Found::Ready).await;
        while let Some(at) = place {
            let Some(entry) = next(files, &mut file, at, held.room()).await? else { break };
            place = entry.next;
            number += 1;
            say_what_it_is(entry, number, held, None, tell).await?;
        }
        return Ok((None, Ok(())));
    };
    let mut saving = files.save(path_of(to)?).await?;
    tell.fact(Found::Ready).await;
    saving.write_text(header(KINDS[usize::from(kind == Kind::Library)].name, 1)).await?;
    while let Some(at) = place {
        let mut reading = Reading::new(held.room());
        let after = saving.read_text(&mut file, at, |part| reading.see(&part)).await?.break_value();
        let Some(entry) = reading.finish(after) else { break };
        place = entry.next;
        number += 1;
        match say_what_it_is(entry, number, held, Some(&mut saving), tell).await {
            Ok(()) => {}
            Err(broken @ Failure::Trouble(_)) => return Ok((Some(saving), Err(broken))),
            Err(other) => return Err(other),
        }
    }
    Ok((Some(saving), Ok(())))
}

async fn say_what_it_is(
    entry: Entry,
    number: u32,
    held: &Held,
    mut to: Option<&mut Saving<'_>>,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let Entry { name, kept, .. } = entry;
    let mut keep = async |signal: Signal<'_>| {
        let Some(to) = &mut to else { return Ok(()) };
        let written = to.write_text(signal.lines(name.as_str())).await;
        if written.is_err() {
            tell.fact(Found::Unsaved { name: name.clone(), number }).await;
        }
        written.map_err(Failure::from)
    };
    let read = kept.map_err(Failure::from).and_then(|kept| kept.signal(held).ok_or(Reason::Damaged.into()));
    let raw = match read {
        Ok(Signal::Raw(raw)) => raw,
        Ok(known @ Signal::Known(_)) => {
            keep(known).await?;
            tell.fact(Found::Known).await;
            return Ok(());
        }
        Err(broken) => {
            tell.fact(Found::Broken { name, number }).await;
            return Err(broken);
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
