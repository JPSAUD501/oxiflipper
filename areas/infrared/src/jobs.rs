// SPDX-License-Identifier: GPL-3.0-only

//! Does the works of the screens over the ports. It knows no driver, so it runs on a computer too.

use core::{cell::Cell, cmp::Ordering, ops::ControlFlow};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text, free_name, is_same_name};
use oxiflipper_files::{Header, Line as Written, Part, Place, header};
use oxiflipper_infrared::{
    Code, Edit as Change, Editor, File as Kind, Group, Index, KINDS, Message, SILENCE, Signal, SignalReader, Spot,
    model, name,
};
use oxiflipper_ports::{Clock, Ear, Files, Folder, Heard as Came, Listening, Path, Pins, Saving, Sender, Stop, Unsent};
use oxiflipper_signal::{Carrier, Pulse, Repeat};
use oxiflipper_storage::{Error, File, Place as Entries, Stamp};
use oxiflipper_ui::{Choice, Ending, card_code};

use crate::{
    ASSETS, FOLDER, Found, HearAs, Hearing, Held, Looks, REMOTE, Reason, Trouble,
    button::{Button, Kind as Of},
    held::{Lines, OnCard},
    keys::{Heard, Learned, MOST, Purpose, State},
    light::{Out, Unlit, find},
    screen::{LIBRARIES, Library},
    work::{Edit, Given, How, Piece, ROWS, To, What, Which, Work, length_of, row},
};

const CARD: &str = "/ext/";
const SAVED: Folder = Folder::new("infrared");
const PACKS: Folder = Folder::new("infrared/assets");
/// What was learned and not saved. It is a remote like any other, and says in two comments what it is for.
const DRAFT: &str = "/ext/infrared/.draft.ir";
const KIND: &str = "Kind: ";
const FOR: &str = "For: ";
/// From the start of one signal of a library to the start of the next, in milliseconds. It is time for the person to see
/// what happened.
const EACH: u64 = 100;
/// Between two presses that a program asked for.
const APART: u64 = 50;

/// What a work may use of the device.
pub struct Ports<'p> {
    pub files: Files<'p>,
    pub ear: &'p mut dyn Ear,
    pub out: Option<Out<'p>>,
    pub pins: &'p mut dyn Pins,
    pub clock: &'p dyn Clock,
}

pub(crate) enum Failure {
    Stopped,
    Trouble(Trouble),
    /// The card did not do it.
    Card(Error),
}

pub(crate) type Result<T> = core::result::Result<T, Failure>;

impl From<Reason> for Failure {
    fn from(reason: Reason) -> Self {
        Self::Trouble(reason.into())
    }
}

impl From<oxiflipper_files::Error> for Failure {
    fn from(error: oxiflipper_files::Error) -> Self {
        Self::Trouble(error.into())
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

/// Does it to its end, or until it is told to stop.
pub async fn run(work: &Work, ports: Ports<'_>, held: &mut Held, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let Ports { mut files, ear, out, pins, clock } = ports;
    let result = match work {
        Work::Open { path } => stop.race(|| open(&mut files, path.as_str(), held, tell)).await,
        Work::Look { path, place } => stop.race(|| look(&mut files, path.as_str(), *place, held, tell)).await,
        Work::Remotes => stop.race(|| remotes(&mut files, SAVED, tell)).await,
        Work::Packs => stop.race(|| remotes(&mut files, PACKS, tell)).await,
        Work::Follow { hear_as } => stop.race(|| follow(ear, *hear_as, held, tell)).await,
        Work::Decode { from, to } => {
            let to = to.as_ref().map(Line::as_str);
            match stop.race(|| decode(&mut files, from.as_str(), to, held, tell)).await {
                // What came before a signal that is none is worth having.
                Ok(Ok((Some(saving), end))) => Ok(saving.finish().await.map_err(Failure::from).and(end)),
                other => other.map(|decoded| decoded.and_then(|(_, end)| end)),
            }
        }
        Work::Waits => stop.race(|| waits(&mut files, tell)).await,
        Work::Module => stop.race(|| find(pins, clock, tell)).await.map(|pin| {
            drop(pin);
            Ok(())
        }),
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
        Work::List { path, name, from } => {
            stop.race(|| facts(&mut files, path.as_str(), name.as_str(), *from, held, tell)).await
        }
        Work::Libraries { from } => stop.race(|| libraries(&mut files, *from, held, tell)).await,
        Work::Send { what, how, from } => match out {
            Some(out) => {
                let unlit = Unlit { out, from: *from, pins, clock };
                stop.race(|| send(&mut files, unlit, what, *how, held, stop, tell)).await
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
    };
    match result {
        Ok(Ok(())) => Ending::Done,
        Err(_) | Ok(Err(Failure::Stopped)) => Ending::Stopped,
        Ok(Err(Failure::Trouble(trouble))) => {
            let code = trouble.reason.code();
            if trouble != Reason::of(code).into() {
                tell.fact(Found::Trouble(trouble)).await;
            }
            Ending::Failed(code)
        }
        Ok(Err(Failure::Card(error))) => Ending::Failed(card_code(error)),
    }
}

/// A new one goes in the folder of the remotes, which is made when it is not there.
fn path_of(path: &str) -> Result<Path<'_>> {
    let rest = path.strip_prefix(CARD).ok_or(Reason::Gone)?;
    let own = path.strip_prefix(FOLDER).and_then(|rest| rest.strip_prefix('/'));
    let path = own.map_or_else(|| Folder::CARD.path(rest), |rest| SAVED.path(rest));
    path.map_err(|_| Reason::Gone.into())
}

/// A signal without its lengths, which are in the room of [`Held`].
#[derive(Clone, Copy)]
enum Kept {
    Known(Message),
    Raw(Carrier, usize),
}

impl Kept {
    fn signal(self, held: &Held) -> Option<Signal<'_>> {
        match self {
            Self::Known(message) => Some(Signal::Known(message)),
            Self::Raw(carrier, count) => held.recorded(carrier, count).map(Signal::Raw),
        }
    }
}

/// One signal of a file.
struct Entry {
    name: Line,
    place: Place,
    kept: core::result::Result<Kept, oxiflipper_files::Error>,
    /// Of all that it is, without its name.
    digest: u32,
    /// How long the line of its name is.
    named: u32,
    /// Where its last field ends, and whether that has the end of a line.
    end: u32,
    is_closed: bool,
    /// Where the next one is.
    next: Option<Place>,
    /// Where the file says which device it is of, and after it which one the next is of. 0 when it does not.
    models: [u32; 2],
}

/// The first signal from this place on. A recording that is longer than `lengths` is broken.
async fn next(files: &mut Files<'_>, file: &mut File, from: Place, lengths: &mut [u32]) -> Result<Option<Entry>> {
    let mut reading = Reading::new(lengths);
    let next = files.read_text(file, from, |part| reading.see(&part)).await?.break_value();
    Ok(reading.finish(next))
}

/// What was read so far of one signal.
struct Reading<'l> {
    reader: SignalReader<'l>,
    entry: Option<Entry>,
    kept: Option<core::result::Result<Kept, oxiflipper_files::Error>>,
    /// Where the file said last which device it is of.
    model: u32,
}

impl<'l> Reading<'l> {
    fn new(lengths: &'l mut [u32]) -> Self {
        Self { reader: SignalReader::new(lengths), entry: None, kept: None, model: 0 }
    }

    /// It breaks with the place of the next signal.
    fn see(&mut self, part: &Part<'_>) -> ControlFlow<Place> {
        match (name(part), &mut self.entry) {
            (Some(_), Some(_)) => return ControlFlow::Break(part.place),
            (Some(name), None) => {
                self.entry = Some(Entry {
                    name: Line::of(name),
                    place: part.place,
                    kept: Err(oxiflipper_files::Error {
                        line: part.place.line,
                        fault: oxiflipper_files::Fault::Missing("type"),
                    }),
                    digest: FNV,
                    named: part.raw.len() as u32,
                    end: 0,
                    is_closed: false,
                    next: None,
                    models: [self.model, 0],
                });
            }
            (None, Some(entry)) => match part.field {
                Some(field) if field.key != "name" => entry.digest = digest(entry.digest, part.raw),
                Some(_) => {}
                None if model(part.raw).is_some() => entry.models[1] = part.place.offset,
                None => {}
            },
            (None, None) if model(part.raw).is_some() => self.model = part.place.offset,
            (None, None) => {}
        }
        if let Some(entry) = &mut self.entry {
            if part.field.is_some() {
                (entry.end, entry.is_closed) = (part.end(), part.raw.ends_with(b"\n"));
            }
            match self.reader.read(part) {
                _ if self.kept.is_some() => {}
                Ok(None) => {}
                Ok(Some(Signal::Known(message))) => self.kept = Some(Ok(Kept::Known(message))),
                Ok(Some(Signal::Raw(raw))) => self.kept = Some(Ok(Kept::Raw(raw.carrier(), raw.lengths().len()))),
                Err(error) => self.kept = Some(Err(error)),
            }
        }
        ControlFlow::Continue(())
    }

    fn finish(mut self, next: Option<Place>) -> Option<Entry> {
        let entry = self.entry?;
        let missing = self.reader.finish().map(Err);
        let kept = self.kept.or(missing).unwrap_or(entry.kept);
        Some(Entry { kept, next, ..entry })
    }
}

const FNV: u32 = 0x811C_9DC5;

/// FNV-1a, in 32 bits, without the end of a line.
fn digest(start: u32, bytes: &[u8]) -> u32 {
    digest_all(start, bytes.trim_ascii_end())
}

fn digest_all(start: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(start, |digest, byte| (digest ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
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

/// The index of a library, which is a file beside it.
struct Shelf {
    file: File,
    index: Index,
}

impl Shelf {
    /// There is none for a library of the person, nor for one of ours that they changed.
    async fn of(files: &mut Files<'_>, path: &str) -> Option<Self> {
        let library = files.stat(path_of(path).ok()?).await.ok()?;
        let shelf = Self::any(files, path, Some(library.modified)).await?;
        (u64::from(shelf.index.library) == library.size).then_some(shelf)
    }

    /// The one that has this name, whatever became of the library. `at_least` is how new it has to be.
    async fn any(files: &mut Files<'_>, path: &str, at_least: Option<Stamp>) -> Option<Self> {
        let beside = Line::from_format(format_args!("{path}{}", Index::TYPE));
        let there = files.stat(path_of(beside.as_str()).ok()?).await.ok()?;
        let mut file = files.open(path_of(beside.as_str()).ok()?).await.ok()?;
        let index = Index::of(&record(files, &mut file, 0).await?)?;
        let is_whole = index.end() == there.size && at_least.is_none_or(|stamp| stamp <= there.modified);
        is_whole.then_some(Self { file, index })
    }

    async fn group(&mut self, files: &mut Files<'_>, at: u8) -> Option<Group> {
        if at >= self.index.names {
            return None;
        }
        Some(Group::of(&record(files, &mut self.file, self.index.name_at(at.into())).await?))
    }

    async fn named(&mut self, files: &mut Files<'_>, name: &str) -> Option<Group> {
        for at in 0..self.index.names {
            let group = self.group(files, at).await?;
            if is_same_name(group.name(), name) {
                return Some(group);
            }
        }
        None
    }

    /// The name of the signals that say this.
    async fn code(&mut self, files: &mut Files<'_>, message: &Message) -> Option<Group> {
        let wanted = Code::order(message);
        let (mut start, mut end) = (0, self.index.codes);
        while start < end {
            let middle = start + (end - start) / 2;
            let code = Code::of(&record(files, &mut self.file, self.index.code_at(middle)).await?)?;
            match Code::order(&code.message).cmp(&wanted) {
                Ordering::Less => start = middle + 1,
                Ordering::Equal => return self.group(files, code.name).await,
                Ordering::Greater => end = middle,
            }
        }
        None
    }

    async fn spot(&mut self, files: &mut Files<'_>, at: u32) -> Option<Spot> {
        Some(Spot::of(&record(files, &mut self.file, self.index.spot_at(at)).await?))
    }
}

async fn record<const SIZE: usize>(files: &mut Files<'_>, file: &mut File, at: u64) -> Option<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    let count = files.read(file, at, &mut bytes).await.ok()?;
    (count == SIZE).then_some(bytes)
}

/// What kind of file it is.
async fn kind(files: &mut Files<'_>, file: &mut File) -> Result<Kind> {
    let mut header = Header::new(KINDS);
    let read = |part: Part<'_>| match header.read(&part) {
        Ok(None) => ControlFlow::Continue(()),
        Ok(Some((kind, _))) => ControlFlow::Break(Ok(kind)),
        Err(error) => ControlFlow::Break(Err(error)),
    };
    match files.read_text(file, Place::START, read).await? {
        ControlFlow::Break(kind) => Ok(kind?),
        ControlFlow::Continue(()) => Err(Reason::NotInfrared.into()),
    }
}

async fn open(files: &mut Files<'_>, path: &str, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut file = files.open(path_of(path)?).await?;
    if kind(files, &mut file).await? == Kind::Library {
        let give = async |name: &str, count| tell.fact(Found::Group { name: Line::of(name), count }).await;
        return groups(files, &mut file, path, held, give).await;
    }
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let Some(entry) = next(files, &mut file, place, held.room()).await? else { break };
        let state = match entry.kept {
            Ok(Kept::Known(_)) => State::Known,
            Ok(Kept::Raw(..)) => State::Raw,
            Err(_) => State::Broken,
        };
        from = entry.next;
        tell.fact(Found::Key { name: entry.name, place: entry.place, state }).await;
    }
    Ok(())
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

async fn remotes(files: &mut Files<'_>, folder: Folder, tell: &Tell<'_, Found>) -> Result<()> {
    let mut from = Entries::default();
    loop {
        let mut found = None;
        let see = |listed: oxiflipper_ports::Listed<'_>| {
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

/// Whether something was learned and not saved.
async fn waits(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<()> {
    if files.stat(path_of(DRAFT)?).await.is_ok() {
        tell.fact(Found::Waits).await;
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

async fn open_draft(files: &mut Files<'_>, held: &Held) -> Result<File> {
    let OnCard { is_there, size, .. } = *held.on_card();
    // A computer may have changed it.
    if !is_there || files.stat(path_of(DRAFT)?).await?.size != size {
        return Err(Reason::Gone.into());
    }
    Ok(files.open(path_of(DRAFT)?).await?)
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

/// One that was learned, from memory or from the draft.
async fn recorded<'h>(files: &mut Files<'_>, heard: Heard, held: &'h mut Held) -> Result<Signal<'h>> {
    if let (None, Heard::Recorded { at, .. }) = (held.signal(heard), heard) {
        let lines =
            held.on_card().places.get(usize::from(at)).copied().filter(|place| place.end > 0).ok_or(Reason::Gone)?;
        let place = Place { offset: lines.start, line: 1 };
        let mut file = open_draft(files, held).await?;
        let entry = next(files, &mut file, place, held.rest()).await?.ok_or(Reason::Gone)?;
        let Kept::Raw(carrier, count) = entry.kept? else { return Err(Reason::Gone.into()) };
        return held.in_rest(carrier, count).map(Signal::Raw).ok_or(Reason::Gone.into());
    }
    held.signal(heard).ok_or(Reason::Gone.into())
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
    // A button that is held is one press.
    let is_new = |found: &Found| !matches!(found, Found::Again(_));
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

/// The signals of a library with one name. The first one is number 1.
struct Signals<'a> {
    path: &'a str,
    name: &'a str,
    /// The first one that is wanted.
    from: u32,
    number: u32,
    last: Option<u32>,
    /// Where the file says which device this one is of. 0 when it does not.
    model: u32,
    place: Option<Place>,
    way: Way,
}

/// How the next signal is found.
enum Way {
    Unknown,
    /// By the index. `left` is how often this one still goes out.
    Index {
        shelf: Shelf,
        group: Group,
        place: Place,
        left: u8,
    },
    /// By reading all that is before it.
    Reading,
}

impl<'a> Signals<'a> {
    const fn new(path: &'a str, name: &'a str, from: u32) -> Self {
        Self { path, name, from, number: 0, last: None, model: 0, place: Some(Place::START), way: Way::Unknown }
    }

    /// The next one, and whether it is the one before again.
    async fn next(
        &mut self,
        files: &mut Files<'_>,
        file: &mut File,
        lengths: &mut [u32],
    ) -> Result<Option<(Entry, bool)>> {
        if let Way::Unknown = self.way {
            self.way = self.by_index(files).await.unwrap_or(Way::Reading);
        }
        if let Way::Index { .. } = self.way {
            match self.next_spot(files).await {
                Some(None) => return Ok(None),
                Some(Some((place, is_again))) => {
                    let entry = next(files, file, place, lengths).await?;
                    if let Some(entry) = entry.filter(|entry| is_same_name(entry.name.as_str(), self.name)) {
                        return Ok(Some((entry, is_again)));
                    }
                }
                None => {}
            }
            // It is not the index of this file, whatever it says. The number is still the one that is wanted.
            (self.from, self.number, self.way) = (self.number.max(1), 0, Way::Reading);
        }
        while let Some(place) = self.place {
            let Some(entry) = next(files, file, place, lengths).await? else { break };
            self.place = entry.next;
            let [before, after] = entry.models;
            self.model = if before > 0 { before } else { self.model };
            let is_it = is_same_name(entry.name.as_str(), self.name);
            let is_again = self.last == Some(entry.digest);
            if is_it {
                (self.number, self.last) = (self.number + u32::from(!is_again), Some(entry.digest));
            }
            if is_it && self.number >= self.from {
                return Ok(Some((entry, is_again)));
            }
            self.model = if after > 0 { after } else { self.model };
        }
        Ok(None)
    }

    async fn by_index(&self, files: &mut Files<'_>) -> Option<Way> {
        let mut shelf = Shelf::of(files, self.path).await?;
        let group = shelf.named(files, self.name).await?;
        Some(Way::Index { shelf, group, place: Place::START, left: 0 })
    }

    /// Where the next one is, and whether it is the one before again. There is none after the last one, and no answer
    /// when the index has none.
    async fn next_spot(&mut self, files: &mut Files<'_>) -> Option<Option<(Place, bool)>> {
        let Way::Index { shelf, group, place, left } = &mut self.way else { return None };
        if let Some(less) = left.checked_sub(1) {
            *left = less;
            return Some(Some((*place, true)));
        }
        self.number = (self.number + 1).max(self.from);
        if self.number > group.count {
            return Some(None);
        }
        let spot = shelf.spot(files, group.first + self.number - 1).await?;
        (*place, *left, self.model) = (spot.place, spot.times.saturating_sub(1), spot.model);
        Some(Some((spot.place, false)))
    }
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
    if let What::Learned(heard) = what {
        let signal = recorded(files, *heard, held).await?;
        return go_out(unlit, &signal, how, is_toggled, stop, tell).await;
    }
    let found = match what {
        What::Learned(_) | What::Given(_) | What::Typed(..) => None,
        What::Saved { path, place } => {
            let mut file = files.open(path_of(path.as_str())?).await?;
            Some(next(files, &mut file, *place, held.room()).await?.ok_or(Reason::Gone)?)
        }
        What::Named { path, name } => Some(named(files, path.as_str(), name.as_str(), held).await?.1),
        What::Numbered { path, name, number } => {
            let mut file = files.open(path_of(path.as_str())?).await?;
            let mut signals = Signals::new(path.as_str(), name.as_str(), *number);
            let (entry, _) = signals.next(files, &mut file, held.room()).await?.ok_or(Reason::Gone)?;
            Some(entry)
        }
    };
    let signal = match (found, what) {
        (Some(entry), _) => entry.kept?.signal(held),
        (None, What::Given(signal)) => Some(given(files, signal, held).await?),
        (None, What::Typed(carrier, lengths)) => typed(*carrier, lengths.iter(), held),
        (None, _) => None,
    };
    go_out(unlit, &signal.ok_or(Reason::Gone)?, how, is_toggled, stop, tell).await
}

async fn given<'h>(files: &mut Files<'_>, signal: &Given, held: &'h mut Held) -> Result<Signal<'h>> {
    match signal {
        Given::Message(message) => Ok(Signal::Known(*message)),
        Given::Raw(carrier, lengths) => Ok(typed(*carrier, lengths.iter(), held).ok_or(Reason::Damaged)?),
        Given::File(carrier, path) => {
            let count = lengths_of(files, path.as_str(), held.room()).await?;
            Ok(Signal::Raw(held.recorded(*carrier, count).ok_or(Reason::Damaged)?))
        }
    }
}

/// Reads a file with nothing but lengths, and says how many there are.
async fn lengths_of(files: &mut Files<'_>, path: &str, room: &mut [u32]) -> Result<usize> {
    /// The longest number that one can be, and one more letter to see that a word is longer.
    const WORD: usize = 8;
    let mut file = files.open(path_of(path)?).await?;
    let (mut bytes, mut kept, mut at, mut count) = ([0; 128], 0, 0, 0);
    loop {
        // The start of a word that goes on in the next part is still there.
        let new = files.read(&mut file, at, &mut bytes[kept..]).await?;
        at += new as u64;
        let there = &bytes[..kept + new];
        let is_last = kept + new < bytes.len();
        let whole = match there.iter().rposition(u8::is_ascii_whitespace) {
            _ if is_last => there.len(),
            Some(end) if there.len() - end <= WORD => end,
            _ => return Err(Reason::Damaged.into()),
        };
        for word in there[..whole].split(u8::is_ascii_whitespace).filter(|word| !word.is_empty()) {
            let length = str::from_utf8(word).ok().and_then(length_of).ok_or(Reason::Damaged)?;
            *room.get_mut(count).ok_or(Reason::TooLong)? = length;
            count += 1;
        }
        if is_last {
            return Ok(count);
        }
        kept = there.len() - whole;
        bytes.copy_within(whole.., 0);
    }
}

fn typed(carrier: Carrier, lengths: impl Iterator<Item = u32>, held: &mut Held) -> Option<Signal<'_>> {
    let count = held.room().iter_mut().zip(lengths).map(|(place, length)| *place = length).count();
    held.recorded(carrier, count).map(Signal::Raw)
}

async fn go_out(
    unlit: Unlit<'_>,
    signal: &Signal<'_>,
    how: How,
    is_toggled: bool,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let clock = unlit.clock;
    let mut lit = unlit.choose(tell).await?;
    let sender = &mut lit.sender;
    match how {
        How::Held => play(sender, signal, is_toggled, || stop.is_wanted()).await,
        How::For(length) => {
            let end = clock.now() + u64::from(length);
            play(sender, signal, is_toggled, || stop.is_wanted() && clock.now() < end).await?;
            tell.progress(1, 1);
            if stop.is_wanted() { Ok(()) } else { Err(Failure::Stopped) }
        }
        How::Times(times) => {
            for sent in 1..=times {
                play(sender, signal, is_toggled ^ (sent % 2 == 0), || false).await?;
                tell.progress(sent, times);
                if sent == times {
                    break;
                }
                if !stop.is_wanted() {
                    return Err(Failure::Stopped);
                }
                clock.sleep(APART).await;
            }
            Ok(())
        }
    }
}

async fn play(
    sender: &mut Sender<'_>,
    signal: &Signal<'_>,
    is_toggled: bool,
    is_wanted: impl FnMut() -> bool,
) -> Result<()> {
    let mut codes = Repeat::new(signal.play(is_toggled), signal.least_sends(), is_wanted);
    sender.play(signal.carrier(), &mut codes).await.map_err(|unsent| match unsent {
        Unsent::Stopped => Failure::Stopped,
        Unsent::Late => Reason::Late.into(),
        Unsent::Source(never) => match never {},
    })
}

/// Its place, from 0, and what it is. "#12" is the twelfth one, when none is called that. Without a name it is the only
/// one there.
async fn named(files: &mut Files<'_>, path: &str, wanted: &str, held: &mut Held) -> Result<(usize, Entry)> {
    let mut file = files.open(path_of(path)?).await?;
    kind(files, &mut file).await?;
    let number: Option<u32> = wanted.strip_prefix('#').and_then(|number| number.parse().ok());
    let mut from = Some(Place::START);
    let mut by_number = None;
    for at in 0.. {
        let Some(place) = from else { break };
        let Some(entry) = next(files, &mut file, place, held.room()).await? else { break };
        if wanted.is_empty() {
            return entry.next.is_none().then_some((at, entry)).ok_or(Reason::Gone.into());
        }
        if entry.name.as_str() == wanted {
            return Ok((at, entry));
        }
        if number == Some(at as u32 + 1) {
            by_number = Some((at, place));
        }
        from = entry.next;
    }
    let (at, place) = by_number.ok_or(Reason::Gone)?;
    let entry = next(files, &mut file, place, held.room()).await?.ok_or(Reason::Gone)?;
    Ok((at, entry))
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

async fn go_through(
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
            play(&mut lit.sender, &signal, is_toggled, || false).await?;
        }
        if !stop.is_wanted() {
            return Err(Failure::Stopped);
        }
        clock.until(start + EACH).await;
    }
    if is_any { Ok(()) } else { Err(Reason::Gone.into()) }
}

/// Whether nothing has this path. If something does, the free name that is most like it is told.
async fn is_free(files: &mut Files<'_>, path: &str, tell: &Tell<'_, Found>) -> Result<bool> {
    let is_there = async |files: &mut Files<'_>, path: &str| match files.stat(path_of(path)?).await {
        Ok(_) => Ok::<_, Failure>(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error.into()),
    };
    if !is_there(files, path).await? {
        return Ok(true);
    }
    let (_, file) = path.rsplit_once('/').unwrap_or_default();
    let stem = file.strip_suffix(REMOTE).unwrap_or(file);
    for tried in 1_u32.. {
        // The names before this one are taken.
        let left = Cell::new(tried);
        let free = free_name(stem, |_| left.replace(left.get().saturating_sub(1)) > 0).ok_or(Reason::Taken)?;
        let path = Line::from_format(format_args!("{FOLDER}/{}{REMOTE}", free.as_str()));
        if !is_there(files, path.as_str()).await? {
            tell.fact(Found::Free(free)).await;
            break;
        }
    }
    Ok(false)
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

/// The name of a new button, or the same with this number when the remote has one with that name.
fn numbered(name: &Line, number: u32) -> Line {
    if number > 1 { Line::from_format(format_args!("{} {number}", name.as_str())) } else { name.clone() }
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

/// Finds what changes, in a remote that is one.
async fn scan<'e>(files: &mut Files<'_>, file: &mut File, change: Change<'e>) -> Result<Editor<'e>> {
    if kind(files, file).await? != Kind::Remote {
        return Err(Reason::NotInfrared.into());
    }
    let mut editor = Editor::new(change);
    let see = |part: Part<'_>| {
        editor.scan(&part);
        ControlFlow::<()>::Continue(())
    };
    files.read_text(file, Place::START, see).await?.is_break();
    Ok(editor)
}

/// Another signal for a button, which keeps its name and its place.
async fn replace<'f>(files: &'f mut Files<'_>, path: &str, at: usize, signal: Signal<'_>) -> Result<Saving<'f>> {
    let mut file = files.open(path_of(path)?).await?;
    let editor = scan(files, &mut file, Change::Delete { at }).await?;
    let mut old = Line::default();
    let mut left = at;
    let see = |part: Part<'_>| match name(&part) {
        Some(name) if left == 0 => {
            old = Line::of(name);
            ControlFlow::Break(())
        }
        Some(_) => {
            left -= 1;
            ControlFlow::Continue(())
        }
        None => ControlFlow::Continue(()),
    };
    files.read_text(&mut file, Place::START, see).await?.is_break();
    let mut pieces = editor.pieces().ok_or(Reason::Gone)?;
    let mut saving = files.save(path_of(path)?).await?;
    // The header is always before it.
    saving.write_pieces(&mut file, &mut pieces.by_ref().take(1)).await?;
    saving.write_text(signal.lines(old.as_str())).await?;
    saving.write_pieces(&mut file, &mut pieces).await?;
    Ok(saving)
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
            let signal = given(files, signal, held).await?;
            return replace(files, path, at, signal).await;
        }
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
