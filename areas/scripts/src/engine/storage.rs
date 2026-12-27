// SPDX-License-Identifier: GPL-3.0-only

//! The module `storage`, as Momentum's scripts know it. What a function needs of the card is an [`Errand`], and the files
//! themselves are in [`store`](super::store).
//!
//! What does not work gives what Momentum gives then: `false`, `undefined` or nothing. Why, is in `storage.lastError`. Only
//! the functions of a disk image throw, as they do there.

use core::ops::ControlFlow;

use oxiflipper_design::Text as Written;
use oxiflipper_script::{
    Bytes, CallId, Choice, Class, Fault, Kept, List, Object, OneOf, ScriptDoor, Text, Value, Values,
};
use oxiflipper_storage::{Error, Info, Place, Stamp};
use oxiflipper_trash::join;

use super::Ports;
use super::devices::{Called, Device, Needs, Which};
use super::life::{Reply, refuse};
use super::paths::Where;
use super::store::{Access, Cards, How, PIECE, Store, Why};
use super::things::things;
use crate::work::Refusal;

/// The functions of the module, and those of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Open,
    Exists(Sort),
    List,
    MakeFolder,
    Stat,
    /// With all that is in it, or only one that has nothing in it.
    Remove(bool),
    Rename,
    Copy,
    Space,
    NextName,
    IsSame,
    IsInside,
    Init,
    Mount,
    Quit,

    Close,
    IsOpen,
    Read,
    Write,
    /// From where it is, or from the start.
    Seek(bool),
    Tell,
    Cut,
    Size,
    IsAtEnd,
    CopyTo,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    File,
    Folder,
    Any,
}

things! {
    Does, Which::Storage.first();
    Storage {
        "openFile": Does::Open,
        "fileExists": Does::Exists(Sort::File),
        "directoryExists": Does::Exists(Sort::Folder),
        "fileOrDirExists": Does::Exists(Sort::Any),
        "readDirectory": Does::List,
        "makeDirectory": Does::MakeFolder,
        "stat": Does::Stat,
        "remove": Does::Remove(false),
        "rmrf": Does::Remove(true),
        "rename": Does::Rename,
        "copy": Does::Copy,
        "fsInfo": Does::Space,
        "nextAvailableFilename": Does::NextName,
        "arePathsEqual": Does::IsSame,
        "isSubpathOf": Does::IsInside,
        "virtualInit": Does::Init,
        "virtualMount": Does::Mount,
        "virtualQuit": Does::Quit,
    }
    File true {
        "close": Does::Close,
        "isOpen": Does::IsOpen,
        "read": Does::Read,
        "write": Does::Write,
        "seekRelative": Does::Seek(true),
        "seekAbsolute": Does::Seek(false),
        "tell": Does::Tell,
        "truncate": Does::Cut,
        "size": Does::Size,
        "eof": Does::IsAtEnd,
        "copyTo": Does::CopyTo,
    }
}

impl Choice for Access {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("r", Self { reads: true, writes: false }),
        ("w", Self { reads: false, writes: true }),
        ("rw", Self { reads: true, writes: true }),
    ];
}

impl Choice for How {
    const CHOICES: &'static [(&'static str, Self)] = &[
        ("open_existing", Self::Existing),
        ("open_always", Self::Always),
        ("open_append", Self::Append),
        ("create_new", Self::New),
        ("create_always", Self::Emptied),
    ];
}

/// How a script gets what it reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum As {
    Text,
    Bytes,
}

impl Choice for As {
    const CHOICES: &'static [(&'static str, Self)] = &[("ascii", Self::Text), ("binary", Self::Bytes)];
}

/// What a call of the script needs of the card. A file is its place among the open ones.
enum Job {
    Open(Where, Access, How),
    Close(u8),
    /// So many bytes, of which some are in a value already that has room for all.
    Read {
        file: u8,
        to: As,
        count: usize,
        done: usize,
        made: Option<Value>,
    },
    Write {
        file: u8,
        done: usize,
    },
    Grow(u8, u64),
    Cut(u8),
    CopyTo {
        from: u8,
        to: u8,
        left: u64,
    },
    Look(Where),
    List {
        folder: Where,
        next: Place,
        made: Option<List>,
    },
    MakeFolder(Where),
    Remove(Where),
    Rename(Where, Where),
    Copy(Where, Where),
    Space(Where),
    NextName {
        folder: Where,
        number: u32,
    },
    Init(Where),
    Mount,
    Quit,
}

struct Errand {
    call: CallId,
    does: Does,
    job: Job,
    /// The card may have done it already, when nobody was there to hear so.
    is_tried: bool,
}

/// Why a part of an errand was the last one.
enum Halt {
    Why(Why),
    /// Something is wrong with the script, or it has no memory left.
    Fault(Fault),
}

impl From<Why> for Halt {
    fn from(why: Why) -> Self {
        Self::Why(why)
    }
}

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Self::Why(error.into())
    }
}

impl From<Fault> for Halt {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

/// How a call goes on.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
enum Begun {
    Is(Value),
    Needs(Job),
    /// A file that no script reaches any more may be in the way, and nobody looked for one yet.
    Tidies,
}

/// The files of a script, and what it waits for of them.
pub struct Storage {
    /// The name of the script, for the trash.
    script: Written<32>,
    /// What the script got with `require`, which says what went wrong.
    module: Option<Kept>,
    store: Store,
    errand: Option<Errand>,
}

/// How many things of a folder are looked at in one part, and how long their names can be together.
const ENTRIES: usize = 4;
const NAMES: usize = 256;

impl Device for Storage {
    const CLASSES: &'static [Class] = CLASSES;
    /// What is open can be opened again by its path, so a job has nothing that somebody else could want.
    type Held<'p> = ();

    fn holds<'p>(_: &mut Ports<'p>) {}

    fn new(script: &str) -> Self {
        Self { script: Written::of(script), module: None, store: Store::new(), errand: None }
    }

    fn module(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        // It has a field that changes.
        let module = values.new_handle(Thing::Storage.id(), 0)?;
        self.module = Some(values.keep(module.into())?);
        Ok(module.into())
    }

    fn call(&mut self, values: &mut dyn Values, called: Called, (): &mut ()) -> Result<Reply, Fault> {
        let does = find(called.class, called.item).ok_or(Refusal::Later.fault())?;
        match self.begin(values, does, called.is_tidy) {
            Ok(Begun::Is(value)) => Ok(value.into()),
            Ok(Begun::Needs(job)) => {
                self.errand = Some(Errand { call: called.id, does, job, is_tried: false });
                Ok(Reply::Later)
            }
            Ok(Begun::Tidies) => Ok(Reply::Tidies),
            Err(Halt::Why(why)) => failed(values, does, 0, why, self.module.as_ref()).map(Reply::Value),
            Err(Halt::Fault(fault)) => Err(fault),
        }
    }

    fn gone(&mut self, number: u32) {
        self.store.gone(number);
    }

    fn left(&mut self, call: CallId) {
        self.errand.take_if(|errand| errand.call == call);
    }

    fn needs(&self, values: Option<&dyn Values>) -> Option<Needs> {
        if self.store.has_left() {
            return Some(Needs { room: None, is_long: false });
        }
        let job = &self.errand.as_ref()?.job;
        let room = match job {
            Job::Read { made: None, count, .. } => (128 + count, 8),
            Job::List { made, folder, .. } => {
                let there = values.zip(*made).map_or(0, |(values, list)| values.length(list));
                (2048 + 2 * NAMES + ENTRIES * folder.as_str().len() + 16 * there, 48)
            }
            _ => (512, 16),
        };
        Some(Needs { room: Some(room), is_long: matches!(job, Job::Remove(_) | Job::Copy(..) | Job::Space(_)) })
    }

    async fn does(&mut self, script: &mut dyn ScriptDoor, _: &mut Self::Held<'_>, ports: &mut Ports<'_>) {
        let mut cards = Cards::new(ports, &self.script);
        if self.store.has_left() {
            return self.store.close_left(&mut cards).await;
        }
        let Some(errand) = &mut self.errand else { return };
        let Some(values) = script.values() else { return };
        let end = match errand.part(&mut self.store, values, &mut cards).await {
            Ok(None) => return,
            Ok(Some(value)) => Ok(value),
            Err(Halt::Why(why)) => failed(values, errand.does, errand.written(), why, self.module.as_ref()),
            Err(Halt::Fault(fault)) => Err(fault),
        };
        let call = errand.call;
        self.errand = None;
        match end {
            Ok(value) => script.answer(call, value),
            Err(fault) => script.fail(call, fault),
        };
    }

    fn gives_up(&mut self) -> Option<CallId> {
        self.errand.take().map(|errand| errand.call)
    }

    async fn rests(&mut self, ports: &mut Ports<'_>) {
        // What was written is on the card already.
        _ = self.store.rests(&mut Cards::new(ports, &self.script)).await;
    }

    async fn ends(&mut self, has_failed: bool, ports: &mut Ports<'_>) {
        let half = self.errand.take().and_then(|errand| match errand.job {
            Job::Write { file, .. } | Job::Grow(file, _) | Job::CopyTo { to: file, .. } => Some(file),
            _ => None,
        });
        self.store.end(has_failed, half, &mut Cards::new(ports, &self.script)).await;
    }
}

impl Storage {
    /// Another module made this for the script.
    pub fn made(&mut self, place: &Where) {
        self.store.made(place);
    }

    fn begin(&mut self, values: &mut dyn Values, does: Does, is_tidy: bool) -> Result<Begun, Halt> {
        let job = match does {
            Does::Open => {
                let place = place(values, 0)?;
                let access: OneOf<Access> = values.argument(1)?;
                let how: OneOf<How> = values.argument(2)?;
                let place = open_to_scripts(place?)?;
                let is_in_use = self.store.is_in_use(&place, access.0.writes || how.0 == How::Emptied);
                match is_in_use || !self.store.has_place() {
                    true if !is_tidy => return Ok(Begun::Tidies),
                    true if is_in_use => return Err(Why::InUse.into()),
                    true => return Err(Why::TooManyOpen.into()),
                    false => Job::Open(place, access.0, how.0),
                }
            }
            Does::Exists(_) | Does::Stat => Job::Look(open_to_scripts(place(values, 0)??)?),
            Does::List => Job::List { folder: open_to_scripts(place(values, 0)??)?, next: Place::START, made: None },
            Does::MakeFolder => Job::MakeFolder(open_to_scripts(place(values, 0)??)?),
            Does::Remove(_) => match self.whole(place(values, 0)??, is_tidy)? {
                Some(place) => Job::Remove(place),
                None => return Ok(Begun::Tidies),
            },
            Does::Rename => {
                let (from, to) = (place(values, 0)?, place(values, 1)?);
                let (from, to) = (self.whole(from?, is_tidy)?, self.whole(to?, is_tidy)?);
                let Some((from, to)) = from.zip(to) else { return Ok(Begun::Tidies) };
                if from.on != to.on {
                    return Err(Why::OtherDisk.into());
                }
                Job::Rename(from, to)
            }
            Does::Copy => {
                let (from, to) = (place(values, 0)?, place(values, 1)?);
                let (from, to) = (from?, open_to_scripts(to?)?);
                if from.has_secrets() {
                    return Err(Why::Secret.into());
                }
                match self.store.is_in_use(&from, false) || self.store.is_in_use(&to, true) {
                    true if !is_tidy => return Ok(Begun::Tidies),
                    true => return Err(Why::InUse.into()),
                    false => Job::Copy(from, to),
                }
            }
            Does::Space => Job::Space(place(values, 0)??),
            Does::NextName => {
                let folder = place(values, 0)?;
                let _: (Text, Text, u32) = (values.argument(1)?, values.argument(2)?, values.argument(3)?);
                Job::NextName { folder: folder?, number: 0 }
            }
            Does::IsSame => return Ok(Begun::Is(Value::bool(place(values, 0)??.is(&place(values, 1)??)))),
            Does::IsInside => {
                let (folder, one) = (place(values, 0)?, place(values, 1)?);
                let (folder, one) = (folder?, one?);
                // Momentum says so of a folder and itself, too.
                return Ok(Begun::Is(Value::bool(one.is(&folder) || one.is_inside(&folder))));
            }

            Does::Init if self.store.has_image() => return Err(Why::HasImage.into()),
            Does::Init => match self.whole(place(values, 0)??, is_tidy)? {
                Some(place) => Job::Init(place),
                None => return Ok(Begun::Tidies),
            },
            Does::Mount | Does::Quit if !self.store.has_image() => return Err(Why::NoImage.into()),
            Does::Mount => Job::Mount,
            Does::Quit => Job::Quit,

            _ => return self.begin_with_file(values, does),
        };
        Ok(Begun::Needs(job))
    }

    /// A place that nothing else uses, for what changes all of it. None is for one that has to be tidied up first.
    fn whole(&self, place: Where, is_tidy: bool) -> Result<Option<Where>, Halt> {
        if place.is_root() || place.has_secrets() {
            return Err(Why::Secret.into());
        }
        match self.store.is_in_use(&place, true) {
            true if is_tidy => Err(Why::InUse.into()),
            is_in_use => Ok((!is_in_use).then_some(place)),
        }
    }

    fn begin_with_file(&mut self, values: &mut dyn Values, does: Does) -> Result<Begun, Halt> {
        let this = self.store.find(values.this(Thing::File.id())?);
        // The values that it gets are wrong or right, whether it is open or not.
        let (mut to, mut count, mut offset, mut other) = (As::Text, 0, 0.0, None);
        match does {
            Does::Read => {
                let (how, bytes): (OneOf<As>, u32) = (values.argument(0)?, values.argument(1)?);
                (to, count) = (how.0, u64::from(bytes));
            }
            Does::Write => count = given_bytes(values)?.len() as u64,
            Does::Seek(_) => offset = libm::trunc(values.argument::<f64>(0)?),
            Does::CopyTo => {
                let target = values.given(0).and_then(|target| values.handle(target, Thing::File.id()));
                other = Some(self.store.find(target.ok_or(Fault::BadArgument(0))?));
                count = u64::from(values.argument::<u32>(1)?);
            }
            _ => {}
        }
        if does == Does::IsOpen {
            return Ok(Begun::Is(Value::bool(this.is_some())));
        }
        let file = this.ok_or(Why::Closed)?;
        if does == Does::Close {
            return Ok(if self.store.close(file) { Begun::Is(Value::TRUE) } else { Begun::Needs(Job::Close(file)) });
        }
        let one = self.store.get(file)?;
        match does {
            Does::Read | Does::CopyTo if !one.access.reads => return Err(Why::NotToRead.into()),
            Does::Write | Does::Cut if !one.access.writes => return Err(Why::NotToWrite.into()),
            _ => {}
        }
        let job = match does {
            Does::Tell => return Ok(Begun::Is(values.new_number(one.at as f64)?)),
            Does::Size => return Ok(Begun::Is(values.new_number(one.size as f64)?)),
            Does::IsAtEnd => return Ok(Begun::Is(Value::bool(one.at >= one.size))),
            Does::Seek(from_here) => {
                let to = if from_here { one.at as f64 + offset } else { offset };
                if to.is_nan() || to < 0.0 {
                    return Err(Why::BeforeStart.into());
                }
                let to = to as u64;
                if one.access.writes && to > one.size {
                    Job::Grow(file, to)
                } else {
                    one.at = to.min(one.size);
                    return Ok(Begun::Is(Value::TRUE));
                }
            }
            Does::Read => {
                let count = count.min(one.size.saturating_sub(one.at)) as usize;
                Job::Read { file, to, count, done: 0, made: None }
            }
            Does::Write => Job::Write { file, done: 0 },
            Does::Cut => Job::Cut(file),
            _ => {
                let to = other.flatten().ok_or(Why::Closed)?;
                if to == file {
                    return Err(Why::InUse.into());
                }
                if !self.store.get(to)?.access.writes {
                    return Err(Why::NotToWrite.into());
                }
                Job::CopyTo { from: file, to, left: count }
            }
        };
        Ok(Begun::Needs(job))
    }
}

impl Errand {
    /// How many bytes were written before something went wrong.
    const fn written(&self) -> usize {
        match self.job {
            Job::Write { done, .. } => done,
            _ => 0,
        }
    }

    /// Does one part, and gives the answer when it was the last one.
    async fn part(
        &mut self,
        store: &mut Store,
        values: &mut dyn Values,
        cards: &mut Cards<'_>,
    ) -> Result<Option<Value>, Halt> {
        let is_tried = &mut self.is_tried;
        match &mut self.job {
            Job::Open(place, access, how) => {
                let at = store.open(place, *access, *how, is_tried, cards).await?;
                let number = store.number(at).unwrap_or_default();
                return Ok(Some(values.new_handle(Thing::File.id(), number)?.into()));
            }
            Job::Close(file) => store.put_in_place(*file, is_tried, cards).await?,
            Job::Read { file, to, count, done, made } => {
                let mut piece = [0; PIECE];
                let room = PIECE.min(*count - *done);
                let read = store.read(*file, *done as u64, &mut piece[..room], cards).await?;
                if read < room {
                    return Err(Error::Changed.into());
                }
                let whole = if *count <= PIECE {
                    match to {
                        As::Text => values.new_text(&piece[..read])?,
                        As::Bytes => values.new_buffer(&piece[..read])?,
                    }
                } else {
                    let whole = match *made {
                        Some(made) => made,
                        None => values.new_space(*to == As::Text, *count)?,
                    };
                    values.fill(whole, *done, &piece[..read]);
                    *made = Some(whole);
                    whole
                };
                *done += read;
                if done < count {
                    return Ok(None);
                }
                store.get(*file)?.at += *count as u64;
                return Ok(Some(whole));
            }
            Job::Write { file, done } => {
                let bytes = given_bytes(values)?;
                let rest = bytes.get(*done..).unwrap_or_default();
                let piece = rest.get(..PIECE).unwrap_or(rest);
                store.write(*file, piece, cards).await?;
                *done += piece.len();
                let (done, whole) = (*done, bytes.len());
                return Ok(if done < whole { None } else { Some(values.new_number(whole as f64)?) });
            }
            Job::Grow(file, to) => {
                if !store.grow(*file, *to, cards).await? {
                    return Ok(None);
                }
            }
            Job::Cut(file) => store.cut(*file, cards).await?,
            Job::CopyTo { from, to, left } => {
                let mut piece = [0; PIECE];
                let room = (*left).min(PIECE as u64) as usize;
                let read = store.read(*from, 0, &mut piece[..room], cards).await?;
                store.write(*to, &piece[..read], cards).await?;
                store.get(*from)?.at += read as u64;
                *left -= read as u64;
                if read < room {
                    return Err(Why::EndsBefore.into());
                }
                if *left > 0 {
                    return Ok(None);
                }
            }
            Job::Look(place) => {
                let info = store.look(place, cards).await?;
                return match self.does {
                    Does::Exists(sort) => Ok(Some(Value::bool(info.is_some_and(|info| match sort {
                        Sort::File => !info.is_folder,
                        Sort::Folder => info.is_folder,
                        Sort::Any => true,
                    })))),
                    _ => {
                        let info = info.ok_or(Error::NotFound)?;
                        let named = values.given(0).unwrap_or(Value::UNDEFINED);
                        let whole = values.new_text(place.shown().as_str().as_bytes())?;
                        Ok(Some(entry(values, named, whole, info)?.into()))
                    }
                };
            }
            Job::List { folder, next, made } => {
                let list = match *made {
                    Some(list) => list,
                    None => *made.insert(values.new_list()?),
                };
                let mut names = Written::<NAMES>::default();
                let mut found = [None; ENTRIES];
                let mut count = 0;
                let each = |listed: oxiflipper_ports::Listed<'_>| {
                    // Nothing opens one with such a name.
                    if listed.is_cut {
                        return ControlFlow::Continue(());
                    }
                    let start = names.as_str().len();
                    let end = start + listed.name.len();
                    let Some(place) = found.get_mut(count).filter(|_| end <= NAMES) else {
                        return ControlFlow::Break(());
                    };
                    listed.name.chars().for_each(|letter| _ = names.push(letter));
                    *place = Some((start, end, listed.info));
                    count += 1;
                    ControlFlow::Continue(())
                };
                let rest = store.list(folder, *next, each, cards).await?;
                for (start, end, info) in found.into_iter().flatten() {
                    let name = names.as_str().get(start..end).unwrap_or_default();
                    let whole = match join(folder.shown().as_str(), name) {
                        Some(whole) => values.new_text(whole.as_str().as_bytes())?,
                        None => Value::UNDEFINED,
                    };
                    let name = values.new_text(name.as_bytes())?;
                    let one = entry(values, name, whole, info)?;
                    let time = values.get(one, "accessTime")?;
                    values.set(one, "timestamp", time)?;
                    values.append(list, one.into())?;
                }
                return Ok(match rest {
                    Some(place) => {
                        *next = place;
                        None
                    }
                    None => Some(list.into()),
                });
            }
            Job::MakeFolder(place) => store.make_folder(place, cards).await?,
            Job::Remove(place) => store.remove(place, self.does == Does::Remove(true), cards).await?,
            Job::Rename(from, to) => store.rename(from, to, is_tried, cards).await?,
            Job::Copy(from, to) => store.copy(from, to, is_tried, cards).await?,
            Job::Space(place) => {
                let space = store.space(place.on, cards).await?;
                let object = values.new_object()?;
                for (name, bytes) in [("totalSpace", space.total), ("freeSpace", space.free)] {
                    let bytes = values.new_number(bytes as f64)?;
                    values.set(object, name, bytes)?;
                }
                return Ok(Some(object.into()));
            }
            Job::NextName { folder, number } => {
                let name = next_name(values, *number)?;
                let end = values.argument::<Text>(2)?;
                let end: Written<NAMES> = super::texts::cut(values.text(end));
                let place = Written::<NAMES>::from_format(format_args!("{}{}", name.as_str(), end.as_str()));
                let place = join(folder.shown().as_str(), place.as_str()).ok_or(Error::BadName)?;
                if store.look(&Where::new(place.as_str().as_bytes())?, cards).await?.is_some() {
                    *number += 1;
                    return Ok(None);
                }
                return Ok(Some(values.new_text(name.as_str().as_bytes())?));
            }
            Job::Init(place) => store.init(place, cards).await?,
            Job::Mount => store.mount(cards).await?,
            Job::Quit => store.quit(cards).await?,
        }
        Ok(Some(if matches!(self.does, Does::Init | Does::Mount | Does::Quit) {
            Value::UNDEFINED
        } else {
            Value::TRUE
        }))
    }
}

/// The place that an argument names. That it is no text is an error of the script, and that it is no path is not.
fn place(values: &dyn Values, index: u8) -> Result<Result<Where, Why>, Fault> {
    let path: Text = values.argument(index)?;
    Ok(Where::new(values.text(path)))
}

fn open_to_scripts(place: Where) -> Result<Where, Why> {
    if place.is_secret() { Err(Why::Secret) } else { Ok(place) }
}

/// What a script wants to write.
fn given_bytes(values: &dyn Values) -> Result<&[u8], Fault> {
    let given = values.given(0).unwrap_or(Value::UNDEFINED);
    if let Some(text) = values.read_as::<Text>(given) {
        return Ok(values.text(text));
    }
    values.argument::<Bytes>(0).map(|bytes| values.bytes(bytes))
}

/// The name that a script wants with this number, or as it is for number 0. What is too long is cut before the number, so
/// that the name that comes is one that nothing has.
fn next_name(values: &dyn Values, number: u32) -> Result<Written<NAMES>, Fault> {
    let name: Text = values.argument(1)?;
    let name: Written<NAMES> = super::texts::cut(values.text(name));
    if number == 0 {
        return Ok(name);
    }
    let digits = Written::<10>::from_format(format_args!("{number}"));
    let most = (values.argument::<u32>(3)? as usize).min(NAMES).saturating_sub(digits.as_str().len());
    let name = name.as_str();
    // Without room for one letter, nothing of the name is left.
    let end = if most == 0 { name.len() } else { name.floor_char_boundary(most) };
    Ok(Written::from_format(format_args!("{}{}", &name[..end], digits.as_str())))
}

/// What a script hears of a file or a folder.
fn entry(values: &mut dyn Values, name: Value, whole: Value, info: Info) -> Result<Object, Fault> {
    let object = values.new_object()?;
    let size = values.new_number(info.size as f64)?;
    let time = values.new_number(seconds(info.modified) as f64)?;
    let is_folder = Value::bool(info.is_folder);
    for (name, value) in
        [("path", name), ("fullPath", whole), ("isDirectory", is_folder), ("size", size), ("accessTime", time)]
    {
        values.set(object, name, value)?;
    }
    Ok(object)
}

/// The seconds from 1970 to a moment, or 0 when nobody knew the time.
fn seconds(at: Stamp) -> i64 {
    if at == Stamp::EARLIEST {
        return 0;
    }
    // The year begins in March, so that the day more of some years is its last one.
    let (year, month) = (i64::from(at.year), i64::from(at.month));
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + i64::from(at.day) - 1;
    let before = 719_468;
    (days - before) * 86_400 + i64::from(at.hour) * 3600 + i64::from(at.minute) * 60 + i64::from(at.second)
}

/// What a script gets for something that did not work, which is what Momentum gives.
fn failed(
    values: &mut dyn Values,
    does: Does,
    written: usize,
    why: Why,
    module: Option<&Kept>,
) -> Result<Value, Fault> {
    if let Some(module) = module.and_then(|kept| values.read_as::<Object>(values.kept(kept))) {
        let text = values.new_text(why.text().as_bytes())?;
        values.set(module, "lastError", text)?;
    }
    let refused = match (does, why) {
        (Does::Init, Why::HasImage) => (Refusal::HasImage, "Virtual already setup"),
        (Does::Init, Why::BadImage) => (Refusal::BadImage, "Virtual init failed"),
        (Does::Init, _) => (Refusal::BadImage, "Open file failed"),
        (Does::Mount, Why::NoImage) => (Refusal::NoImage, "Virtual mount failed"),
        (Does::Mount, _) => (Refusal::BadImage, "Virtual mount failed"),
        (Does::Quit, _) => (Refusal::NoImage, "Virtual quit failed"),
        (Does::Open | Does::List | Does::Stat | Does::Space, _) => return Ok(Value::UNDEFINED),
        (Does::Write, _) => return values.new_number(written as f64),
        (Does::Tell | Does::Size, _) => return values.new_number(0.0),
        (Does::IsAtEnd, _) => return Ok(Value::TRUE),
        (Does::NextName, _) => return Ok(values.given(1).unwrap_or(Value::UNDEFINED)),
        (Does::Read, _) => {
            let to: OneOf<As> = values.argument(0)?;
            return if to.0 == As::Text { values.new_text(b"") } else { values.new_buffer(b"") };
        }
        _ => return Ok(Value::FALSE),
    };
    Err(refuse(values, refused.0, refused.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_so_many_seconds() {
        let at = |year, month, day, hour, minute, second| seconds(Stamp { year, month, day, hour, minute, second });
        assert_eq!(at(2000, 2, 29, 12, 30, 10), 951_827_410);
        assert_eq!(at(2000, 3, 1, 0, 0, 0), 951_868_800);
        assert_eq!(at(2026, 12, 26, 17, 40, 0), 1_798_306_800);
        assert_eq!(seconds(Stamp::EARLIEST), 0);
    }
}
