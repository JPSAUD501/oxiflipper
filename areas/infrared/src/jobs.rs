// SPDX-License-Identifier: GPL-3.0-only

//! Does the works of the screens over the ports. It knows no driver, so it runs on a computer too. Each part has a
//! function that does its own works, and what is in here is in more than one of them.

use core::{cell::Cell, ops::ControlFlow};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, free_name};
use oxiflipper_files::{Header, Part, Place};
use oxiflipper_infrared::{Edit as Change, Editor, File as Kind, KINDS, Message, Signal, SignalReader, model, name};
use oxiflipper_ports::{Clock, Ear, Files, Folder, Path, Pins, Saving, Sender, Stop, Stopped, Unsent};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::{Carrier, Repeat};
use oxiflipper_storage::{Error, File, Place as Entries};
use oxiflipper_ui::{Ending, card_code};

use crate::{
    FOLDER, Found, Held, REMOTE, Reason, Trouble,
    held::OnCard,
    keys::{Heard, State},
    light::{Out, Unlit},
    work::{Given, How},
};

mod editing;
mod learning;
mod library;
mod remote;
mod universal;

pub use editing::run_editing;
pub use learning::run_learning;
pub use remote::run;
pub use universal::run_universal;

const CARD: &str = "/ext/";
const SAVED: Folder = Folder::new("infrared");
/// What was learned and not saved. It is a remote like any other, and says in two comments what it is for.
const DRAFT: &str = "/ext/infrared/.draft.ir";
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

/// How a work ended, for whoever wanted it. What is wrong with a file is told before that.
async fn ending(result: core::result::Result<Result<()>, Stopped>, tell: &Tell<'_, Found>) -> Ending {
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

/// It is a work of another part, which the shell never gives to this one.
const OTHER: Ending = Ending::Failed(ProblemCode::Unsupported);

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

/// Gives the buttons of a remote. Of a library it says only that it is one.
async fn open(files: &mut Files<'_>, path: &str, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut file = files.open(path_of(path)?).await?;
    if kind(files, &mut file).await? == Kind::Library {
        tell.fact(Found::Library).await;
        return Ok(());
    }
    buttons(files, &mut file, held, tell).await
}

async fn buttons(files: &mut Files<'_>, file: &mut File, held: &mut Held, tell: &Tell<'_, Found>) -> Result<()> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let Some(entry) = next(files, file, place, held.room()).await? else { break };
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

async fn open_draft(files: &mut Files<'_>, held: &Held) -> Result<File> {
    let OnCard { is_there, size, .. } = *held.on_card();
    // A computer may have changed it.
    if !is_there || files.stat(path_of(DRAFT)?).await?.size != size {
        return Err(Reason::Gone.into());
    }
    Ok(files.open(path_of(DRAFT)?).await?)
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

fn given<'h>(signal: &Given, held: &'h mut Held) -> Option<Signal<'h>> {
    match signal {
        Given::Message(message) => Some(Signal::Known(*message)),
        Given::Raw(carrier, lengths) => {
            let count = held.room().iter_mut().zip(lengths.iter()).map(|(place, length)| *place = length).count();
            held.recorded(*carrier, count).map(Signal::Raw)
        }
    }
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
        How::Held => play(sender, signal, is_toggled, &mut || stop.is_wanted()).await,
        How::For(length) => {
            let end = clock.now() + u64::from(length);
            play(sender, signal, is_toggled, &mut || stop.is_wanted() && clock.now() < end).await?;
            tell.progress(1, 1);
            if stop.is_wanted() { Ok(()) } else { Err(Failure::Stopped) }
        }
        How::Times(times) => {
            for sent in 1..=times {
                play(sender, signal, is_toggled ^ (sent % 2 == 0), &mut || false).await?;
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
    is_wanted: &mut dyn FnMut() -> bool,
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

/// The name of a new button, or the same with this number when the remote has one with that name.
fn numbered(name: &Line, number: u32) -> Line {
    if number > 1 { Line::from_format(format_args!("{} {number}", name.as_str())) } else { name.clone() }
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
