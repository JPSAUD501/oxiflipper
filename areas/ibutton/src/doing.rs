// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want, with the pins and the card. What it needs comes in through the ports, so it runs the same
//! in the firmware and in a test.

use core::cell::Cell;
use core::ops::ControlFlow;

use oxiflipper_design::{Line, free_name};
use oxiflipper_files::{Error, Fault, Header, Place};
use oxiflipper_ibutton::{Image, KINDS, Key, KeyReader, LARGEST, Memory, Protocol};
use oxiflipper_ports::{Clock, Contact, Files, Folder, Path, Stop, Stopped};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error as CardError;
use oxiflipper_ui::{Ending, Language, Permit, Told, Work as _, card_code};

use crate::{
    Edit, Found, NAMES, New, WINDOW, What, Work, pins,
    subject::{DRAFT, make, path_of},
    words::{memory_of, proposed},
    work::Piece,
};

/// The memory of one key, for all areas together. It is 8 KB, so there is one, and a key that is in no file loses its
/// memory when another one takes the place.
pub struct Shelf {
    pub(crate) memory: Memory,
    /// Which time that an area opened it is for, and the key. There is none when it was only passing through.
    pub(crate) of: Option<(u32, Key)>,
    /// What the draft has, when that is known.
    drafted: Option<Key>,
}

impl Shelf {
    pub const fn new() -> Self {
        Self { memory: [0; LARGEST], of: None, drafted: None }
    }
}

impl Default for Shelf {
    fn default() -> Self {
        Self::new()
    }
}

/// All that the work of this area is done with.
pub struct Bench<'a, C: Contact> {
    pub contact: &'a mut C,
    pub files: Files<'a>,
    pub clock: &'a dyn Clock,
    pub shelf: &'a mut Shelf,
}

/// Why something did not come to its end.
pub(crate) enum Fail {
    Stopped,
    Code(ProblemCode),
}

pub(crate) type Done<T = ()> = Result<T, Fail>;

/// Where to say what was found on the way.
pub(crate) type Tell<'t> = &'t mut dyn FnMut(Told<Found>);

impl From<Stopped> for Fail {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

impl From<ProblemCode> for Fail {
    fn from(code: ProblemCode) -> Self {
        Self::Code(code)
    }
}

impl From<CardError> for Fail {
    fn from(error: CardError) -> Self {
        Self::Code(card_code(error))
    }
}

/// Made when it is missing. Whatever is somewhere else has a folder already.
const KEYS: Folder = Folder::new("ibutton");
const CARD: &str = "/ext/";
/// A name with a higher number is not looked for. With that many keys nobody finds one by its name.
const MOST: u16 = 999;

fn place(path: &Line) -> Done<Path<'_>> {
    let rest = path.as_str().strip_prefix(CARD).ok_or(ProblemCode::Invalid)?;
    Ok(match rest.strip_prefix("ibutton/") {
        Some(rest) => KEYS.path(rest)?,
        None => Folder::CARD.path(rest)?,
    })
}

/// Another number for whatever else a file says. It is never 0, which is any of them.
fn revision(key: &Key, memory: &[u8]) -> u32 {
    let all = key.bytes().iter().chain(memory);
    all.fold(0x811C_9DC5u32, |sum, byte| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193)).max(1)
}

/// The permit when it is for this work, or the end of the work when it needs one.
fn permit_for<'p>(work: &Work, permit: Option<&'p Permit>) -> Result<Option<&'p Permit>, Ending> {
    let permit = permit.filter(|permit| permit.effect() == work.effect());
    if work.effect() > Effect::Listens && permit.is_none() {
        return Err(Ending::Failed(ProblemCode::Refused));
    }
    Ok(permit)
}

fn ended(done: Done) -> Ending {
    match done {
        Ok(()) => Ending::Done,
        Err(Fail::Stopped) => Ending::Stopped,
        Err(Fail::Code(code)) => Ending::Failed(code),
    }
}

impl<C: Contact> Bench<'_, C> {
    /// Does one work of the first part, and says how it ended. `opening` is which time that an area opened the work is
    /// for. It stops at once.
    pub async fn run(
        &mut self,
        work: &Work,
        opening: u32,
        permit: Option<&Permit>,
        stop: &Stop,
        tell: Tell<'_>,
    ) -> Ending {
        let permit = match permit_for(work, permit) {
            Ok(permit) => permit,
            Err(ending) => return ending,
        };
        ended(match stop.race(|| self.begin(work, opening, permit, tell)).await {
            Ok(done) => done,
            Err(Stopped) => Err(Fail::Stopped),
        })
    }

    /// The same for the part that copies. What writes to a key stops where it leaves nothing by halves.
    pub async fn run_copying(
        &mut self,
        work: &Work,
        opening: u32,
        permit: Option<&Permit>,
        stop: &Stop,
        tell: Tell<'_>,
    ) -> Ending {
        let permit = match permit_for(work, permit) {
            Ok(permit) => permit,
            Err(ending) => return ending,
        };
        ended(match (work, permit) {
            (Work::Copy { what, over }, Some(permit)) => self.copy(what, *over, opening, permit, stop, tell).await,
            (Work::CopyMemory { what, over }, Some(permit)) => {
                self.copy_memory(what, *over, opening, permit, stop, tell).await
            }
            (Work::Look, _) => match stop.race(|| pins::look(self.contact, self.clock, tell)).await {
                Ok(()) => Ok(()),
                Err(Stopped) => Err(Fail::Stopped),
            },
            _ => Err(ProblemCode::Unsupported.into()),
        })
    }

    async fn begin(&mut self, work: &Work, opening: u32, permit: Option<&Permit>, tell: Tell<'_>) -> Done {
        match work {
            Work::Read(which) => {
                let key = pins::read(self.contact, self.clock, self.shelf, *which, tell).await;
                self.shelf.of = key.map(|key| (opening, key));
            }
            Work::Search { seconds } => pins::search(self.contact, self.clock, *seconds, tell).await,
            Work::Open { path } => {
                self.open(path, tell).await?;
            }
            Work::Peek { what, from } => {
                let key = self.load(what, opening, tell).await?;
                let from = *from as usize;
                let memory = self.shelf.memory.get(..memory_of(key.protocol())).unwrap_or_default();
                let part = memory.get(from..).filter(|part| !part.is_empty()).ok_or(ProblemCode::Invalid)?;
                let mut bytes = [0; WINDOW];
                bytes.iter_mut().zip(part).for_each(|(place, byte)| *place = *byte);
                tell(Told::Found(Found::Bytes { from: from as u32, bytes }));
            }
            Work::Names { language, kind } => {
                let mut numbers = [1; NAMES];
                for (at, number) in numbers.iter_mut().enumerate() {
                    *number = self.free_number(at, *kind, *language).await?;
                }
                tell(Told::Found(Found::Names(numbers)));
            }
            Work::Save { what, path, is_numbered } => {
                let key = self.load(what, opening, tell).await?;
                let free;
                let path = if self.is_there(path).await? {
                    free = self.free_path(path).await?;
                    tell(Told::Found(Found::Taken(free.clone())));
                    if !is_numbered {
                        return Err(ProblemCode::Exists.into());
                    }
                    &free
                } else {
                    path
                };
                self.save(path, key, tell).await?;
                // Now it has a name. A draft that stays does no harm.
                if self.shelf.drafted == Some(key) && path.as_str() != DRAFT {
                    self.shelf.drafted = None;
                    let _ = self.files.delete(place(&Line::of(DRAFT))?).await;
                }
            }
            Work::Edit { path, revision, edit } => {
                let (key, now) = self.open(path, tell).await?;
                if *revision != 0 && *revision != now {
                    return Err(ProblemCode::Changed.into());
                }
                let key = match edit {
                    Edit::Number { bytes, as_typed } => {
                        make(key.protocol(), bytes.bytes(), *as_typed).ok_or(ProblemCode::Invalid)?
                    }
                    Edit::Memory { at, piece } => {
                        self.put(&key, *at, piece)?;
                        key
                    }
                };
                self.save(path, key, tell).await?;
            }
            Work::Keep(new) => {
                let key = self.load(&What::New(*new), opening, tell).await?;
                self.draft(key, tell).await;
            }
            Work::Put { new, at, piece } => {
                let key = self.load(&What::New(*new), opening, tell).await?;
                self.put(&key, *at, piece)?;
                self.shelf.of = Some((opening, key));
                if self.shelf.drafted == Some(key) {
                    self.draft(key, tell).await;
                }
            }
            Work::Use { what, seconds } => {
                let permit = permit.ok_or(ProblemCode::Refused)?;
                let key = self.load(what, opening, tell).await?;
                pins::be(self.contact, self.clock, self.shelf, key, *seconds, permit, tell).await?;
            }
            // They are in the other part.
            Work::Look | Work::Copy { .. } | Work::CopyMemory { .. } => return Err(ProblemCode::Unsupported.into()),
            Work::Kinds => {}
        }
        Ok(())
    }

    /// Has the memory of the key on the shelf after this.
    pub(crate) async fn load(&mut self, what: &What, opening: u32, tell: Tell<'_>) -> Done<Key> {
        match what {
            What::Saved(path) => self.open(path, tell).await.map(|(key, _)| key),
            What::New(new) => {
                let key = new.key();
                let has_memory = memory_of(key.protocol()) > 0;
                match new {
                    New::Read(_) if has_memory && self.shelf.of != Some((opening, key)) => {
                        return Err(ProblemCode::NotFound.into());
                    }
                    New::Bare(_) if has_memory => {
                        self.shelf.of = None;
                        self.shelf.memory.fill(0);
                    }
                    _ => {}
                }
                Ok(key)
            }
        }
    }

    async fn open(&mut self, path: &Line, tell: Tell<'_>) -> Done<(Key, u32)> {
        self.shelf.of = None;
        let mut file = self.files.open(place(path)?).await?;
        let mut header = Header::new(KINDS);
        let mut memory = Some(&mut self.shelf.memory);
        let mut reader = None;
        let mut line = 1;
        let read = self.files.read_text(&mut file, Place::START, |part| {
            line = part.place.line;
            let step = match &mut reader {
                Some(reader) => KeyReader::read(reader, &part),
                None => match header.read(&part) {
                    Ok(Some((_, version))) => {
                        reader = memory.take().map(|memory| KeyReader::new(version, memory));
                        Ok(None)
                    }
                    Ok(None) => Ok(None),
                    Err(error) => Err(error),
                },
            };
            match step {
                Ok(None) => ControlFlow::Continue(()),
                Ok(Some(key)) => ControlFlow::Break(Ok(key)),
                Err(error) => ControlFlow::Break(Err(error)),
            }
        });
        let error = match read.await? {
            ControlFlow::Break(Ok(key)) => {
                let memory = self.shelf.memory.get(..memory_of(key.protocol())).unwrap_or_default();
                let revision = revision(&key, memory);
                if path.as_str() == DRAFT {
                    self.shelf.drafted = Some(key);
                }
                tell(Told::Found(Found::Opened { key, revision }));
                return Ok((key, revision));
            }
            ControlFlow::Break(Err(error)) => Some(error),
            ControlFlow::Continue(()) => match &reader {
                Some(reader) => reader.finish(),
                None => header.missing().map(|fault| Error { line, fault }),
            },
        };
        let error = error.ok_or(ProblemCode::Damaged)?;
        tell(Told::Found(Found::Broken(error.into())));
        Err(match error.fault {
            Fault::Unknown | Fault::OtherVersion(_) => ProblemCode::Unsupported,
            _ => ProblemCode::Damaged,
        }
        .into())
    }

    /// Changes a few bytes of what is on the shelf.
    fn put(&mut self, key: &Key, at: u32, piece: &Piece) -> Done {
        let (at, bytes) = (at as usize, piece.bytes());
        let memory = self.shelf.memory.get_mut(..memory_of(key.protocol())).unwrap_or_default();
        let place = at.checked_add(bytes.len()).and_then(|end| memory.get_mut(at..end));
        place.ok_or(ProblemCode::Invalid)?.copy_from_slice(bytes);
        Ok(())
    }

    /// Keeps what was read until it has a name. Without a card it is only on the shelf, as before.
    async fn draft(&mut self, key: Key, tell: Tell<'_>) {
        self.shelf.drafted = None;
        let is_kept = self.write(&Line::of(DRAFT), key).await.is_ok();
        self.shelf.drafted = is_kept.then_some(key);
        tell(Told::Found(Found::Kept(is_kept)));
    }

    /// Writes all of the file, with what is on the shelf.
    async fn save(&mut self, path: &Line, key: Key, tell: Tell<'_>) -> Done {
        let revision = self.write(path, key).await?;
        tell(Told::Found(Found::Saved { key, revision }));
        Ok(())
    }

    async fn write(&mut self, path: &Line, key: Key) -> Done<u32> {
        let image = Image::new(key, &self.shelf.memory).ok_or(ProblemCode::Failed)?;
        let mut saving = self.files.save(place(path)?).await?;
        saving.write_text(image.lines()).await?;
        saving.finish().await?;
        Ok(revision(&key, image.memory()))
    }

    async fn is_there(&mut self, path: &Line) -> Done<bool> {
        match self.files.stat(place(path)?).await {
            Ok(_) => Ok(true),
            Err(CardError::NotFound) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// The first number that makes this name of a new key a free one.
    async fn free_number(&mut self, at: usize, kind: Protocol, language: Language) -> Done<u16> {
        for number in 1..=MOST {
            let path = path_of(proposed(at, kind, number, language).as_str()).ok_or(ProblemCode::TooLong)?;
            if !self.is_there(&path).await? {
                return Ok(number);
            }
        }
        Err(ProblemCode::Exists.into())
    }

    async fn free_path(&mut self, path: &Line) -> Done<Line> {
        let (folder, name) = path.as_str().rsplit_once('/').ok_or(ProblemCode::Invalid)?;
        for count in 1..=MOST {
            // The card answers later, so the ones that are taken are gone over again.
            let asked = Cell::new(0);
            let name = free_name(name, |_| asked.replace(asked.get() + 1) < count).ok_or(ProblemCode::TooLong)?;
            let path = Line::from_format(format_args!("{folder}/{}", name.as_str()));
            if path.as_str().len() != folder.len() + 1 + name.as_str().len() {
                return Err(ProblemCode::TooLong.into());
            }
            if !self.is_there(&path).await? {
                return Ok(path);
            }
        }
        Err(ProblemCode::Exists.into())
    }
}
