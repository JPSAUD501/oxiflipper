// SPDX-License-Identifier: GPL-3.0-only

//! Does the works of the screens over the ports. It knows no driver, so it runs on a computer too.

use core::{cell::Cell, ops::ControlFlow};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, free_name, is_same_name};
use oxiflipper_files::{Header, Part, Place, header};
use oxiflipper_infrared::{
    Decoder, Edit as Change, Editor, File as Kind, KINDS, Message, Raw, SILENCE, Signal, SignalReader, name,
};
use oxiflipper_ports::{Clock, Ear, Files, Folder, Heard as Came, Listening, Path, Saving, Sender, Stop, Unsent};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse, Repeat};
use oxiflipper_storage::{Error, File, Place as Entries};
use oxiflipper_ui::Ending;

use crate::{
    ASSETS, FOLDER, Found, HearAs, Hearing, Held, Looks, REMOTE, Reason, Trouble,
    button::Button,
    keys::{Heard, Learned, MOST, Purpose, State},
    work::{Edit, How, ROWS, To, What, Which, Work, row},
};

const CARD: &str = "/ext/";
const SAVED: Folder = Folder::new("infrared");
/// From the start of one signal of a library to the start of the next, in milliseconds. It is time for the person to see
/// what happened.
const EACH: u64 = 100;
/// Between two presses that a program asked for.
const APART: u64 = 50;

/// What a work may use of the device. The one who has the drivers chooses the light that the work says, and gives a
/// [`Sender`] only with a permit.
pub struct Ports<'p> {
    pub files: Files<'p>,
    pub ear: &'p mut dyn Ear,
    pub sender: Option<Sender<'p>>,
    pub clock: &'p dyn Clock,
}

enum Failure {
    Stopped,
    Trouble(Trouble),
}

type Result<T> = core::result::Result<T, Failure>;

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
        Self::from(match error {
            Error::Gone => Reason::NoCard,
            Error::Full | Error::FolderFull => Reason::Full,
            Error::NotFound => Reason::Gone,
            _ => Reason::NotRead,
        })
    }
}

/// Does it to its end, or until it is told to stop.
pub async fn run(work: &Work, ports: Ports<'_>, held: &mut Held, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let Ports { mut files, ear, sender, clock } = ports;
    let result = match work {
        Work::Open { path } => stop.race(|| open(&mut files, path.as_str(), held, tell)).await,
        Work::Look { path, place } => stop.race(|| look(&mut files, path.as_str(), *place, held, tell)).await,
        Work::Remotes => stop.race(|| remotes(&mut files, tell)).await,
        Work::Learn { hear_as, session, most } => {
            held.begin(*session);
            stop.race(|| learn(ear, *hear_as, *most, held, tell)).await
        }
        Work::List { path, name, from } => {
            stop.race(|| facts(&mut files, path.as_str(), name.as_str(), *from, held, tell)).await
        }
        Work::Send { what, how, .. } => match sender {
            Some(sender) => stop.race(|| send(&mut files, sender, what, *how, clock, held, stop, tell)).await,
            None => Ok(Err(Failure::Stopped)),
        },
        Work::Try { path, name, number, .. } => match sender {
            Some(sender) => {
                let signals = Signals::new(path.as_str(), name.as_str(), *number);
                stop.race(|| go_through(&mut files, sender, signals, clock, held, stop, tell)).await
            }
            None => Ok(Err(Failure::Stopped)),
        },
        // From the moment that all of it is written it can be there, so this gets to its end and says which it is.
        Work::Save { to, learned } => match stop.race(|| save(&mut files, to, learned, held, tell)).await {
            Ok(Ok(Some(saving))) => Ok(saving.finish().await.map_err(Failure::from)),
            other => other.map(|saving| saving.map(drop)),
        },
        Work::Collect { path, name, number, to } => {
            let signals = Signals::new(path.as_str(), name.as_str(), *number);
            match stop.race(|| collect(&mut files, signals, to, held, tell)).await {
                Ok(Ok(Some(saving))) => Ok(saving.finish().await.map_err(Failure::from)),
                other => other.map(|saving| saving.map(drop)),
            }
        }
        Work::Edit { path, edit } => match stop.race(|| change(&mut files, path.as_str(), edit, held)).await {
            Ok(Ok(saving)) => Ok(saving.finish().await.map_err(Failure::from)),
            other => other.map(|saving| saving.map(drop)),
        },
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
    /// Where its last field ends, and whether that has the end of a line.
    end: u32,
    is_closed: bool,
    /// Where the next one is.
    next: Option<Place>,
    /// How many times the file says before it, and after it, that what follows is of another device.
    models: [u32; 2],
}

/// The first signal from this place on. A recording that is longer than `lengths` is broken.
async fn next(files: &mut Files<'_>, file: &mut File, from: Place, lengths: &mut [u32]) -> Result<Option<Entry>> {
    let mut reader = SignalReader::new(lengths);
    let mut entry: Option<Entry> = None;
    let mut kept = None;
    let mut models = 0;
    let see = |part: Part<'_>| {
        match (name(&part), &mut entry) {
            (Some(_), Some(_)) => return ControlFlow::Break(part.place),
            (Some(name), None) => {
                entry = Some(Entry {
                    name: Line::of(name),
                    place: part.place,
                    kept: Err(oxiflipper_files::Error {
                        line: part.place.line,
                        fault: oxiflipper_files::Fault::Missing("type"),
                    }),
                    digest: FNV,
                    end: 0,
                    is_closed: false,
                    next: None,
                    models: [models, 0],
                });
            }
            (None, Some(entry)) => match part.field {
                Some(field) if field.key != "name" => entry.digest = digest(entry.digest, part.raw),
                Some(_) => {}
                None => entry.models[1] += u32::from(is_model(part.raw)),
            },
            (None, None) => models += u32::from(is_model(part.raw)),
        }
        if let Some(entry) = &mut entry {
            if part.field.is_some() {
                (entry.end, entry.is_closed) = (part.end(), part.raw.ends_with(b"\n"));
            }
            match reader.read(&part) {
                _ if kept.is_some() => {}
                Ok(None) => {}
                Ok(Some(Signal::Known(message))) => kept = Some(Ok(Kept::Known(message))),
                Ok(Some(Signal::Raw(raw))) => kept = Some(Ok(Kept::Raw(raw.carrier(), raw.lengths().len()))),
                Err(error) => kept = Some(Err(error)),
            }
        }
        ControlFlow::Continue(())
    };
    let next = files.read_text(file, from, see).await?.break_value();
    let Some(entry) = entry else { return Ok(None) };
    let missing = reader.finish().map(Err);
    let kept = kept.or(missing).unwrap_or(entry.kept);
    Ok(Some(Entry { kept, next, ..entry }))
}

const FNV: u32 = 0x811C_9DC5;

/// FNV-1a, in 32 bits.
fn digest(start: u32, bytes: &[u8]) -> u32 {
    let bytes = bytes.trim_ascii_end().iter();
    bytes.fold(start, |digest, byte| (digest ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
}

/// Libraries say which device the signals that follow are of: "# Model: LG 32LD320".
fn is_model(line: &[u8]) -> bool {
    line.strip_prefix(b"#").is_some_and(|rest| rest.trim_ascii_start().starts_with(b"Model"))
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
        return count(files, &mut file, path.starts_with(ASSETS), held, tell).await;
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

/// The different names of a library, with how many signals each one has. Those of the device are in the order that people
/// look for them, and others in that of the file.
async fn count(
    files: &mut Files<'_>,
    file: &mut File,
    is_ours: bool,
    held: &mut Held,
    tell: &Tell<'_, Found>,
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
                let known = Button::named(entry.name.as_str()).filter(|_| is_ours);
                let turn = known.map_or(Button::ALL.len() as u32, |button| button as u32);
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
            tell.fact(Found::Group { name: entry.name, count }).await;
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
    kind(files, &mut file).await?;
    let (mut from, mut position, mut told) = (Some(Place::START), 0, 0);
    while let Some(place) = from {
        let Some(entry) = next(files, &mut file, place, held.room()).await? else { break };
        (from, position) = (entry.next, position + 1);
        if position < first || !wanted.is_empty() && !is_same_name(entry.name.as_str(), wanted) {
            continue;
        }
        let (known, raw) = match entry.kept.ok().and_then(|kept| kept.signal(held)) {
            Some(Signal::Known(message)) => (Some(message), None),
            Some(Signal::Raw(raw)) => (recognize(&raw), Some((raw.carrier().frequency, raw.lengths().len()))),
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

/// What a protocol makes of a recording.
fn recognize(raw: &Raw<'_>) -> Option<Message> {
    let mut decoder = Decoder::default();
    let levels = [Level::High, Level::Low].into_iter().cycle();
    let pulses = raw.lengths().iter().zip(levels).map(|(length, level)| Pulse::new(level, *length));
    let found = pulses.into_iter().find_map(|pulse| decoder.feed(pulse));
    found.or_else(|| decoder.silence()).map(|found| found.message)
}

async fn remotes(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<()> {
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
        let next = match files.list(SAVED.itself(), from, see).await {
            // Nobody saved one yet.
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

async fn learn(
    ear: &mut dyn Ear,
    hear_as: HearAs,
    most: Option<u8>,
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
    loop {
        match listening.hear(&mut pulses).await {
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

/// The signals of a library with one name. The first one is number 1.
struct Signals<'a> {
    path: &'a str,
    name: &'a str,
    /// The first one that is wanted.
    from: u32,
    number: u32,
    last: Option<u32>,
    /// Which device this one is of, counted from the start of the file.
    model: u32,
    place: Option<Place>,
}

impl<'a> Signals<'a> {
    const fn new(path: &'a str, name: &'a str, from: u32) -> Self {
        Self { path, name, from, number: 0, last: None, model: 0, place: Some(Place::START) }
    }

    /// The next one, and whether it is the one before again.
    async fn next(
        &mut self,
        files: &mut Files<'_>,
        file: &mut File,
        lengths: &mut [u32],
    ) -> Result<Option<(Entry, bool)>> {
        while let Some(place) = self.place {
            let Some(entry) = next(files, file, place, lengths).await? else { break };
            self.place = entry.next;
            let [before, after] = entry.models;
            self.model += before;
            let is_it = is_same_name(entry.name.as_str(), self.name);
            let is_again = self.last == Some(entry.digest);
            if is_it {
                (self.number, self.last) = (self.number + u32::from(!is_again), Some(entry.digest));
            }
            if is_it && self.number >= self.from {
                return Ok(Some((entry, is_again)));
            }
            self.model += after;
        }
        Ok(None)
    }
}

#[allow(clippy::too_many_arguments, reason = "each is a thing of its own")]
async fn send(
    files: &mut Files<'_>,
    mut sender: Sender<'_>,
    what: &What,
    how: How,
    clock: &dyn Clock,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let found = match what {
        What::Learned(_) | What::Message(_) => None,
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
    let is_toggled = held.toggle();
    let signal = match (found, what) {
        (Some(entry), _) => entry.kept?.signal(held),
        (None, What::Learned(heard)) => held.signal(*heard),
        (None, What::Message(message)) => Some(Signal::Known(*message)),
        (None, _) => None,
    };
    let signal = signal.ok_or(Reason::Gone)?;
    match how {
        How::Held => play(&mut sender, &signal, is_toggled, || stop.is_wanted()).await,
        How::Times(times) => {
            for sent in 1..=times {
                play(&mut sender, &signal, is_toggled ^ (sent % 2 == 0), || false).await?;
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

async fn go_through(
    files: &mut Files<'_>,
    mut sender: Sender<'_>,
    mut signals: Signals<'_>,
    clock: &dyn Clock,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<()> {
    let mut file = files.open(path_of(signals.path)?).await?;
    let mut is_any = false;
    while let Some((entry, _)) = signals.next(files, &mut file, held.room()).await? {
        let start = clock.now();
        is_any = true;
        tell.progress(signals.number, 0);
        let is_toggled = held.toggle();
        // One that is broken is not a reason to leave the others out.
        if let Some(signal) = entry.kept.ok().and_then(|kept| kept.signal(held)) {
            play(&mut sender, &signal, is_toggled, || false).await?;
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
        let free = free_name(stem, |_| left.replace(left.get().saturating_sub(1)) > 0).ok_or(Reason::Full)?;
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
    held: &Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<Saving<'f>>> {
    let (To::New(path) | To::Path(path) | To::Either(path)) = to;
    let path = path.as_str();
    let is_new = match to {
        To::New(_) if !is_free(files, path, tell).await? => return Ok(None),
        To::New(_) => true,
        To::Path(_) => false,
        To::Either(_) => matches!(files.stat(path_of(path)?).await, Err(Error::NotFound)),
    };
    if is_new {
        if let To::Either(_) = to {
            say_name(learned, 1, tell).await;
        }
        let mut saving = files.save(path_of(path)?).await?;
        saving.write_text(header(KINDS[0].name, 1)).await?;
        add(&mut saving, learned, held, &[1; Learned::MOST]).await?;
        return Ok(Some(saving));
    }
    if let Purpose::Replace(at) = learned.purpose() {
        let (_, heard) = learned.all().next().ok_or(Reason::Gone)?;
        let signal = held.signal(heard).ok_or(Reason::Gone)?;
        return replace(files, path, at, signal).await.map(Some);
    }
    let mut file = files.open(path_of(path)?).await?;
    if kind(files, &mut file).await? != Kind::Remote {
        return Err(Reason::NotInfrared.into());
    }
    let numbers = numbers(files, &mut file, learned).await?;
    if let To::Either(_) = to {
        say_name(learned, numbers[0], tell).await;
    }
    let size = files.stat(path_of(path)?).await?.size;
    let mut last = *b"\n";
    files.read(&mut file, size.saturating_sub(1), &mut last).await?;
    let mut saving = files.save(path_of(path)?).await?;
    saving.copy(&mut file, 0..size).await?;
    if last != *b"\n" {
        saving.write(b"\n").await?;
    }
    add(&mut saving, learned, held, &numbers).await?;
    Ok(Some(saving))
}

async fn say_name(learned: &Learned, number: u32, tell: &Tell<'_, Found>) {
    if let Some((slot, _)) = learned.all().next() {
        tell.fact(Found::Added(numbered(&learned.name(slot), number))).await;
    }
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

async fn add(saving: &mut Saving<'_>, learned: &Learned, held: &Held, numbers: &[u32; Learned::MOST]) -> Result<()> {
    for ((slot, heard), number) in learned.all().zip(numbers) {
        let name = numbered(&learned.name(slot), *number);
        let signal = held.signal(heard).ok_or(Reason::Gone)?;
        saving.write_text(signal.lines(name.as_str())).await?;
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

async fn change<'f>(files: &'f mut Files<'_>, path: &str, edit: &Edit, held: &mut Held) -> Result<Saving<'f>> {
    let (Edit::Rename { which, .. } | Edit::Delete { which } | Edit::Move { which, .. } | Edit::Carrier { which, .. }) =
        edit;
    let at = match which {
        Which::At(at) => *at,
        Which::Named(name) => named(files, path, name.as_str(), held).await?.0,
    };
    let change = match edit {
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
        at += before;
        let is_like = model > 0 && at == model || remote.is_some() && whose(&entry.kept) == remote;
        let own = own(&entry.name);
        if is_like
            && !all[..count].iter().any(|[other, ..]| *other == own)
            && let Some(new) = all.get_mut(count)
        {
            *new = [own, entry.place.offset, entry.end, entry.is_closed.into()];
            count += 1;
        }
        at += after;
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
