// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Line as Written, header};
use oxiflipper_infrared::{KINDS, Message, SILENCE};
use oxiflipper_ports::{Clock, Files, Heard as Came, Listening, Saving, Stop};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Choice, Ending, Language};

use super::{
    DRAFT, FNV, Failure, OTHER, Ports, Result, digest, ending, go_out, library::Shelf, open_draft, path_of, recorded,
    saving::free_like,
};
use crate::{
    ASSETS, FOLDER, Found, HearAs, Hearing, Held, REMOTE, Reason,
    button::Kind as Of,
    held::{Lines, OnCard},
    keys::{Heard, Learned},
    light::Unlit,
    screen::{LIBRARIES, Library},
    words::NEVER_SAVED,
    work::{What, Work},
};

/// A signal that began between two jobs that listen says something again in so many milliseconds.
const LONGEST_GAP: u64 = 30;

pub(super) const KIND: &str = "Kind: ";
pub(super) const FOR: &str = "For: ";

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
        Work::Learn { hear_as, session, most, learned, path, language } => {
            held.begin(*session);
            let Some(ear) = ear else { return Ending::Stopped };
            let mut ear = Hears { listening: Listening::new(ear, SILENCE), pulses: NONE, first: None, clock };
            // The job before this one listened too, and what is left of the signal that it heard is not another one.
            let is_over = core::mem::take(&mut held.is_silent);
            let quiet_at = clock.now() + if is_over { LONGEST_GAP } else { u64::from(SILENCE / 1000) };
            // The person goes on to the next button meanwhile.
            let is_new = match learned {
                Some(learned) => ear.during(keep(&mut files, learned, path.as_str(), *language, held, stop)).await,
                None => false,
            };
            stop.race(|| learn(&mut ear, *hear_as, *most, is_new.then_some(quiet_at), held, tell)).await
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

/// Puts what was learned so far on the card, and says whether that took any time. Without a card it is only in memory.
async fn keep(
    files: &mut Files<'_>,
    learned: &Learned,
    path: &str,
    language: Language,
    held: &mut Held,
    stop: &Stop,
) -> bool {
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
    if !held.on_card().is_there && !matches!(stop.race(|| make_way(files, language)).await, Ok(Ok(()))) {
        return true;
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

/// What was learned before and still waits becomes a remote of its own, because only one can wait.
async fn make_way(files: &mut Files<'_>, language: Language) -> Result<()> {
    let draft = path_of(DRAFT)?;
    match files.stat(draft).await {
        Ok(_) => {}
        Err(Error::NotFound) => return Ok(()),
        Err(error) => return Err(error.into()),
    }
    let wanted = Line::from_format(format_args!("{FOLDER}/{}{REMOTE}", NEVER_SAVED.of(language)));
    let free = free_like(files, wanted.as_str()).await?;
    let path = Line::from_format(format_args!("{FOLDER}/{}{REMOTE}", free.as_str()));
    Ok(files.rename(draft, path_of(path.as_str())?).await?)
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
pub(super) async fn from_draft(files: &mut Files<'_>, learned: &Learned, held: &Held) -> Result<Option<File>> {
    if learned.all().all(|(_, heard)| held.signal(heard).is_some()) {
        return Ok(None);
    }
    open_draft(files, held).await.map(Some)
}

/// Writes one that was learned with this name, from memory or from the draft, and says where it is.
pub(super) async fn add_one(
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

const NONE: [Pulse; 32] = [Pulse::low(0); 32];

/// Listens from the start, also while something else has to be done first.
struct Hears<'p> {
    listening: Listening<'p>,
    pulses: [Pulse; NONE.len()],
    /// What came while something else was done, and when. The ear keeps what comes after it.
    first: Option<(Came, u64)>,
    clock: &'p dyn Clock,
}

impl Hears<'_> {
    /// Does it to its end.
    async fn during<T>(&mut self, work: impl Future<Output = T>) -> T {
        let Self { listening, pulses, first, clock } = self;
        let (mut work, mut hear) = (pin!(work), pin!(listening.hear(pulses)));
        poll_fn(|cx| {
            if first.is_none()
                && let Poll::Ready(came) = hear.as_mut().poll(cx)
            {
                *first = Some((came, clock.now()));
            }
            work.as_mut().poll(cx)
        })
        .await
    }

    /// The pulses, when it is some of them, are at the start of `pulses`.
    async fn next(&mut self) -> (Came, u64) {
        match self.first.take() {
            Some(first) => first,
            None => (self.listening.hear(&mut self.pulses).await, self.clock.now()),
        }
    }
}

/// What comes before `quiet_at` began before anybody listened: a person holds a button for a while.
async fn learn(
    ear: &mut Hears<'_>,
    hear_as: HearAs,
    most: Option<u8>,
    mut quiet_at: Option<u64>,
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
    // A button that is held is one press.
    let is_new = |found: &Found| !matches!(found, Found::Again(_));
    let mut hearing = Hearing::new(hear_as);
    loop {
        let (came, now) = ear.next().await;
        if let (Some(quiet_at), Came::Pulses(_)) = (quiet_at.take(), came)
            && now < quiet_at
        {
            hearing.skip();
        }
        held.is_silent = matches!(came, Came::Silence);
        match came {
            Came::Pulses(count) => {
                for pulse in ear.pulses.iter().take(count) {
                    if let Some(found) = hearing.hear(*pulse, held).filter(is_new) {
                        let is_last = is_last(&found);
                        tell.fact(found).await;
                        if is_last {
                            return Ok(());
                        }
                    }
                }
            }
            Came::Silence => {
                if let Some(found) = hearing.silence(held).filter(is_new) {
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
