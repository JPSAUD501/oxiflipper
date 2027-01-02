// SPDX-License-Identifier: GPL-3.0-only

//! The module `storage`, as Momentum's scripts know it. What a function needs of the card is an [`Errand`], and the files
//! themselves are in [`store`](super::store).
//!
//! What a script does with the files that it has open is in its module. What it does with folders, with paths and with a disk
//! image comes beside that the first time, as [`folders`], because most scripts do none of it.
//!
//! What does not work gives what Momentum gives then: `false`, `undefined` or nothing. Why, is in `storage.lastError`. Only
//! the functions of a disk image throw, as they do there.

use core::ops::ControlFlow;

use oxiflipper_design::Text as Written;
use oxiflipper_ports::{Stand, Stop, Stopped};
use oxiflipper_script::{Bytes, Choice, Fault, Kept, List, Object, OneOf, Text, Value, Values};
use oxiflipper_storage::{Error, Info, Place, Stamp};
use oxiflipper_trash::join;

use super::Ports;
use super::chores::Chore;
use super::devices::{self, Called, Device, Job as Any, Needs, State, States, Which};
use super::life::{Reply, refuse};
use super::paths::{Paths, Where};
use super::store::{Access, Cards, How, PIECE, Store, Why};
use super::texts::utf8;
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

/// What a call of the script needs of the card. Which of it means something is in what the function does.
pub struct Errand {
    does: Does,
    /// The paths that it was given.
    places: [Where; 2],
    /// The file that it was called on, and the one that it writes to, by their places among the open ones.
    file: u8,
    other: u8,
    access: Access,
    how: How,
    to: As,
    /// So many bytes, or how long the file gets.
    count: u64,
    /// How many of them, or how many names were tried.
    done: u64,
    /// Where the next part of a folder is.
    next: Place,
    /// A value that has room for all of it.
    made: Option<Value>,
    /// The card may have done it already, when nobody was there to hear so.
    is_tried: bool,
    /// It is a [`Chore::Files`].
    is_chore: bool,
    /// How that ended, or what the [`folders`] did. What came of it is in `made`.
    end: Option<Result<(), Why>>,
}

impl Errand {
    pub fn needs(&self, values: Option<&dyn Values>) -> Needs {
        let room = match self.does {
            Does::Read if self.made.is_none() => (128 + self.count as usize, 8),
            Does::List => {
                let list =
                    values.zip(self.made).and_then(|(values, made)| Some((values, values.read_as::<List>(made)?)));
                let there = list.map_or(0, |(values, list)| values.length(list));
                (2048 + 2 * NAMES + ENTRIES * self.places[0].as_str().len() + 16 * there, 48)
            }
            _ => (512, 16),
        };
        Needs { room, is_long: matches!(self.does, Does::Remove(_) | Does::Copy | Does::Space) }
    }

    /// Whether the next part of it is for the [`folders`].
    pub const fn is_of_folders(&self) -> bool {
        let is_one = matches!(
            self.does,
            Does::List
                | Does::MakeFolder
                | Does::Stat
                | Does::Remove(_)
                | Does::Rename
                | Does::Space
                | Does::NextName
                | Does::Init
                | Does::Mount
                | Does::Quit
        );
        is_one && !self.is_chore && self.end.is_none()
    }

    fn new(does: Does) -> Self {
        Self {
            does,
            places: [const { Where::NOWHERE }; 2],
            file: 0,
            other: 0,
            access: Access { reads: false, writes: false },
            how: How::Existing,
            to: As::Text,
            count: 0,
            done: 0,
            next: Place::START,
            made: None,
            is_tried: false,
            is_chore: matches!(does, Does::Copy),
            end: None,
        }
    }
}

/// What a function may do with a path.
struct Rule {
    /// It changes all that is there, so nothing in there may be a secret. Else the place itself may be none.
    is_whole: bool,
    /// What is open there is in its way: a file that is written, or any.
    in_use: Option<bool>,
}

impl Does {
    /// How many paths it is given.
    const fn paths(self) -> usize {
        match self {
            Self::Rename | Self::Copy | Self::IsSame | Self::IsInside => 2,
            Self::Mount | Self::Quit => 0,
            _ => 1,
        }
    }

    /// The rule for the path at this place. Without one, what it says tells nothing.
    fn rule(self, at: usize, errand: &Errand) -> Option<Rule> {
        let (is_whole, in_use) = match (self, at) {
            (Self::Open, _) => (false, Some(errand.access.writes || errand.how == How::Emptied)),
            (Self::Exists(_) | Self::Stat | Self::List | Self::MakeFolder, _) => (false, None),
            (Self::Copy, 0) => (true, Some(false)),
            (Self::Copy, _) => (false, Some(true)),
            (Self::Remove(_) | Self::Rename | Self::Init, _) => (true, Some(true)),
            _ => return None,
        };
        Some(Rule { is_whole, in_use })
    }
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

impl From<Stopped> for Halt {
    fn from(stopped: Stopped) -> Self {
        Self::Why(stopped.into())
    }
}

impl From<Fault> for Halt {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

/// How a call goes on.
enum Begun {
    Is(Value),
    /// The card has to do something.
    Needs,
    /// A file that no script reaches any more may be in the way, and nobody looked for one yet.
    Tidies,
}

/// The files of a script, and what it waits for of them.
#[derive(Default)]
pub struct Storage {
    /// The name of the script, for the trash.
    script: Written<32>,
    /// What the script got with `require`, which says what went wrong.
    module: Option<Kept>,
    store: Store,
}

/// How many things of a folder are looked at in one part, and how long their names can be together.
const ENTRIES: usize = 4;
const NAMES: usize = 256;

impl State for Storage {
    /// Where it is, because its files are more than the stack has room for.
    fn begin(&mut self) {
        self.module = None;
        self.store.begin();
    }
}

impl Device for Storage {
    fn module(&mut self, _: &str, values: &mut dyn Values) -> Result<Value, Fault> {
        // It has a field that changes.
        let module = values.new_handle(Thing::Storage.id(), 0)?;
        self.module = Some(values.keep(module.into())?);
        Ok(module.into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        job: &mut Option<Any>,
        ports: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let does = called.does(find)?;
        let Any::Storage(errand) = job.insert(Any::Storage(Errand::new(does))) else { return Ok(Reply::Later) };
        let begun = if called.class == 0 {
            self.begin(values, errand, ports.paths, called.done > 0)
        } else {
            self.begin_with_file(values, errand)
        };
        if let Ok(Begun::Needs) = begun {
            return Ok(Reply::Later);
        }
        *job = None;
        match begun {
            Ok(Begun::Is(value)) => Ok(value.into()),
            Ok(_) => Ok(Reply::Tidies),
            Err(Halt::Why(why)) => failed(values, does, 0, why, self.module.as_ref()).map(Reply::Value),
            Err(Halt::Fault(fault)) => Err(fault),
        }
    }

    fn needs(&self, job: &Any, values: Option<&dyn Values>) -> Option<Needs> {
        let Any::Storage(errand) = job else { return None };
        Some(errand.needs(values))
    }

    fn chore(&self, job: &Any) -> Option<Chore> {
        let Any::Storage(Errand { is_chore: true, end: None, .. }) = job else { return None };
        Some(Chore::Files)
    }

    fn does(
        &mut self,
        values: &mut dyn Values,
        job: &mut Any,
        ports: &mut Ports<'_>,
    ) -> Result<Option<Value>, devices::Halt> {
        let Any::Storage(errand) = job else { return Err(Refusal::Later.into()) };
        match errand.part(&mut self.store, values, Cards::new(ports, self.script.as_str())) {
            Ok(answer) => Ok(answer),
            Err(Halt::Why(Why::Stopped)) => Err(devices::Halt::Stopped),
            Err(Halt::Why(why)) => {
                let written = if errand.does == Does::Write { errand.done as usize } else { 0 };
                Ok(failed(values, errand.does, written, why, self.module.as_ref()).map(Some)?)
            }
            Err(Halt::Fault(fault)) => Err(fault.into()),
        }
    }

    fn has_left(&self) -> bool {
        self.store.has_left()
    }

    fn tidies(&mut self, ports: &mut Ports<'_>) {
        self.store.close_left(Cards::new(ports, self.script.as_str()));
    }

    fn rests(&mut self, ports: &mut Ports<'_>) {
        let stop = Stop::new();
        // What was written is on the card already.
        _ = self.store.rests(Cards::new(ports, self.script.as_str()).until(&stop));
    }

    fn ends(&mut self, has_failed: bool, job: Option<&Any>, ports: &mut Ports<'_>) {
        let half = match job {
            Some(Any::Storage(Errand { does: Does::Write | Does::Seek(_), file, .. })) => Some(*file),
            Some(Any::Storage(Errand { does: Does::CopyTo, other, .. })) => Some(*other),
            _ => None,
        };
        let stop = Stop::new();
        self.store.end(has_failed, half, Cards::new(ports, self.script.as_str()).until(&stop));
    }
}

impl Storage {
    /// It is of the script with this name.
    pub fn is_of(&mut self, script: &str) {
        self.script = Written::of(script);
    }

    /// As [`Store::gone`].
    pub fn gone(&mut self, number: u32) {
        self.store.gone(number);
    }

    /// As [`Store::has_to_end`].
    pub const fn has_to_end(&self) -> bool {
        self.store.has_to_end()
    }

    /// Another module made what has this [number](super::store::number) for the script.
    pub fn made(&mut self, number: u64) {
        self.store.add(number);
    }

    #[inline(never)]
    fn begin(
        &mut self,
        values: &mut dyn Values,
        errand: &mut Errand,
        paths: &dyn Paths,
        is_tidy: bool,
    ) -> Result<Begun, Halt> {
        let (does, has_image) = (errand.does, self.store.has_image());
        match does {
            Does::Init if has_image => return Err(Why::HasImage.into()),
            Does::Mount | Does::Quit if !has_image => return Err(Why::NoImage.into()),
            _ => {}
        }
        // That an argument is no text is an error of the script, and that it is no path is not.
        let mut wrong = None;
        for (at, place) in (0..).zip(errand.places.iter_mut().take(does.paths())) {
            let path: Text = values.argument(at)?;
            if let Err(why) = place.set(values.text(path)) {
                wrong = wrong.or(Some(why));
            }
        }
        match does {
            Does::Open => {
                errand.access = values.argument::<OneOf<Access>>(1)?.0;
                errand.how = values.argument::<OneOf<How>>(2)?.0;
            }
            Does::NextName => {
                let _: (Text, Text, u32) = (values.argument(1)?, values.argument(2)?, values.argument(3)?);
            }
            _ => {}
        }
        if let Some(why) = wrong {
            return Err(why.into());
        }
        let [one, other] = &errand.places;
        let (mut is_in_use, mut is_full) = (false, does == Does::Open && !self.store.has_place());
        for (at, place) in errand.places.iter().enumerate() {
            let Some(rule) = does.rule(at, errand).filter(|_| at < does.paths()) else { continue };
            // All of a disk image can be copied.
            let is_root = place.is_root() && does != Does::Copy;
            if if rule.is_whole { is_root || place.has_secrets() } else { place.is_secret() } {
                return Err(Why::Secret.into());
            }
            is_in_use |= rule.in_use.is_some_and(|changes| self.store.is_in_use(place, changes, paths));
        }
        is_full |= is_in_use;
        match does {
            _ if is_full && !is_tidy => return Ok(Begun::Tidies),
            _ if is_in_use => return Err(Why::InUse.into()),
            _ if is_full => return Err(Why::TooManyOpen.into()),
            Does::Rename if one.on != other.on => return Err(Why::OtherDisk.into()),
            Does::IsSame => return Ok(Begun::Is(Value::bool(paths.is(one, other)))),
            // Momentum says so of a folder and itself, too.
            Does::IsInside => return Ok(Begun::Is(Value::bool(paths.is(other, one) || paths.is_inside(other, one)))),
            _ => {}
        }
        Ok(Begun::Needs)
    }

    #[inline(never)]
    fn begin_with_file(&mut self, values: &mut dyn Values, errand: &mut Errand) -> Result<Begun, Halt> {
        let does = errand.does;
        let this = self.store.find(values.this(Thing::File.id())?);
        // The values that it gets are wrong or right, whether it is open or not.
        let (mut offset, mut other) = (0.0, None);
        match does {
            Does::Read => {
                errand.to = values.argument::<OneOf<As>>(0)?.0;
                errand.count = values.argument::<u32>(1)?.into();
            }
            Does::Write => _ = given_bytes(values)?,
            Does::Seek(_) => offset = libm::trunc(values.argument::<f64>(0)?),
            Does::CopyTo => {
                let target = values.given(0).and_then(|target| values.handle(target, Thing::File.id()));
                other = self.store.find(target.ok_or(Fault::BadArgument(0))?);
                errand.count = values.argument::<u32>(1)?.into();
            }
            _ => {}
        }
        if does == Does::IsOpen {
            return Ok(Begun::Is(Value::bool(this.is_some())));
        }
        let file = this.ok_or(Why::Closed)?;
        errand.file = file;
        if does == Does::Close {
            return Ok(if self.store.close(file) { Begun::Is(Value::TRUE) } else { Begun::Needs });
        }
        let one = self.store.get(file)?;
        match does {
            Does::Read | Does::CopyTo if !one.access.reads => return Err(Why::NotToRead.into()),
            Does::Write | Does::Cut if !one.access.writes => return Err(Why::NotToWrite.into()),
            Does::Tell => return Ok(Begun::Is(values.new_number(one.at as f64)?)),
            Does::Size => return Ok(Begun::Is(values.new_number(one.size as f64)?)),
            Does::IsAtEnd => return Ok(Begun::Is(Value::bool(one.at >= one.size))),
            Does::Seek(from_here) => {
                let to = if from_here { one.at as f64 + offset } else { offset };
                if to.is_nan() || to < 0.0 {
                    return Err(Why::BeforeStart.into());
                }
                errand.count = to as u64;
                if !one.access.writes || errand.count <= one.size {
                    one.at = errand.count.min(one.size);
                    return Ok(Begun::Is(Value::TRUE));
                }
            }
            Does::Read => errand.count = errand.count.min(one.size.saturating_sub(one.at)),
            Does::CopyTo => {
                errand.other = other.ok_or(Why::Closed)?;
                if errand.other == file {
                    return Err(Why::InUse.into());
                }
                if !self.store.get(errand.other)?.access.writes {
                    return Err(Why::NotToWrite.into());
                }
            }
            _ => {}
        }
        Ok(Begun::Needs)
    }
}

/// What [`Chore::Files`] does.
pub fn moves(states: &mut States, job: &mut Any, ports: &mut Ports<'_>, here: Stand<'_>) -> Result<(), Stopped> {
    let (Any::Storage(errand), Some(stored)) = (job, &mut states.lent.stored) else { return Ok(()) };
    let Storage { store, script, .. } = &mut stored.storage;
    let (cards, [from, to]) = (Cards::at(here, ports, script.as_str()), &errand.places);
    let end = match errand.does {
        Does::Copy => store.copy(from, to, &mut errand.is_tried, cards),
        _ => store.throw_away(from, cards),
    };
    if end == Err(Why::Stopped) {
        return Err(Stopped);
    }
    errand.end = Some(end);
    Ok(())
}

/// The code for what is not in the module of a script that only has files open.
pub type Folders = fn(&mut States, &mut dyn Values, &mut Any, &mut Ports<'_>) -> Result<(), devices::Halt>;

/// Does one part. After the last one the errand says how it ended, and the module answers the script.
pub fn folders(
    states: &mut States,
    values: &mut dyn Values,
    job: &mut Any,
    ports: &mut Ports<'_>,
) -> Result<(), devices::Halt> {
    let (Any::Storage(errand), Some(stored)) = (job, &mut states.lent.stored) else { return Ok(()) };
    let Storage { store, script, .. } = &mut stored.storage;
    let end = match errand.folders(store, values, Cards::new(ports, script.as_str())) {
        Ok(false) => return Ok(()),
        Ok(true) => Ok(()),
        Err(Halt::Why(Why::Stopped)) => return Err(devices::Halt::Stopped),
        Err(Halt::Why(why)) => Err(why),
        Err(Halt::Fault(fault)) => return Err(fault.into()),
    };
    errand.end = Some(end);
    Ok(())
}

impl Errand {
    /// Does one part, and gives the answer when it was the last one.
    fn part(&mut self, store: &mut Store, values: &mut dyn Values, cards: Cards<'_>) -> Result<Option<Value>, Halt> {
        let (place, file) = (&self.places[0], self.file);
        match self.does {
            Does::Open => {
                let at = store.open(place, self.access, self.how, &mut self.is_tried, cards)?;
                let number = store.number(at).unwrap_or_default();
                return Ok(Some(values.new_handle(Thing::File.id(), number)?.into()));
            }
            Does::Close => store.put_in_place(file, &mut self.is_tried, cards)?,
            Does::Read => return self.reads(store, values, cards),
            Does::Write => {
                let bytes = given_bytes(values)?;
                let rest = bytes.get(self.done as usize..).unwrap_or_default();
                let piece = rest.get(..PIECE).unwrap_or(rest);
                store.write(file, piece, cards)?;
                self.done += piece.len() as u64;
                let whole = bytes.len() as u64;
                return Ok(if self.done < whole { None } else { Some(values.new_number(whole as f64)?) });
            }
            Does::Seek(_) => {
                if !store.grow(file, self.count, cards)? {
                    return Ok(None);
                }
            }
            Does::Cut => store.cut(file, cards)?,
            Does::CopyTo => {
                if !self.goes_over(store, cards)? {
                    return Ok(None);
                }
            }
            Does::Exists(sort) => {
                let info = store.look(place, cards)?;
                return Ok(Some(Value::bool(info.is_some_and(|info| match sort {
                    Sort::File => !info.is_folder,
                    Sort::Folder => info.is_folder,
                    Sort::Any => true,
                }))));
            }
            // Others did it, or it needed nothing of the card.
            _ => self.end.take().unwrap_or(Ok(()))?,
        }
        Ok(Some(self.made.unwrap_or(match self.does {
            Does::Init | Does::Mount | Does::Quit => Value::UNDEFINED,
            _ => Value::TRUE,
        })))
    }

    /// The same for what the [`folders`] do. Says whether it was the last one.
    fn folders(&mut self, store: &mut Store, values: &mut dyn Values, cards: Cards<'_>) -> Result<bool, Halt> {
        let place = &self.places[0];
        match self.does {
            Does::List => return self.lists(store, values, cards),
            Does::NextName => return self.names(store, values, cards),
            Does::Stat => {
                let info = store.look(place, cards)?.ok_or(Error::NotFound)?;
                let named = values.given(0).unwrap_or(Value::UNDEFINED);
                let whole = values.new_text(place.shown().as_str().as_bytes())?;
                self.made = Some(entry(values, named, whole, info)?.into());
            }
            Does::Space => {
                let space = store.space(place.on, cards)?;
                let object = values.new_object()?;
                for (name, bytes) in [("totalSpace", space.total), ("freeSpace", space.free)] {
                    let bytes = values.new_number(bytes as f64)?;
                    values.set(object, name, bytes)?;
                }
                self.made = Some(object.into());
            }
            Does::Remove(with_all) => {
                self.is_chore = !store.remove(place, with_all, cards)?;
                return Ok(!self.is_chore);
            }
            Does::MakeFolder => store.make_folder(place, cards)?,
            Does::Rename => store.rename(place, &self.places[1], &mut self.is_tried, cards)?,
            Does::Init => store.init(place, cards)?,
            Does::Mount => store.mount(cards)?,
            Does::Quit => store.quit(cards)?,
            _ => {}
        }
        Ok(true)
    }

    // Each of these has something large on the stack.

    #[inline(never)]
    fn reads(&mut self, store: &mut Store, values: &mut dyn Values, cards: Cards<'_>) -> Result<Option<Value>, Halt> {
        let (count, is_text) = (self.count as usize, self.to == As::Text);
        let mut piece = [0; PIECE];
        let room = PIECE.min(count - self.done as usize);
        let read = store.read(self.file, self.done, &mut piece[..room], cards)?;
        if read < room {
            return Err(Error::Changed.into());
        }
        let bytes = &piece[..read];
        let whole = match self.made {
            Some(made) => made,
            None if count > PIECE => values.new_space(is_text, count)?,
            None if is_text => values.new_text(bytes)?,
            None => values.new_buffer(bytes)?,
        };
        if count > PIECE {
            values.fill(whole, self.done as usize, bytes);
            self.made = Some(whole);
        }
        self.done += read as u64;
        if self.done < self.count {
            return Ok(None);
        }
        store.get(self.file)?.at += self.count;
        Ok(Some(whole))
    }

    /// From one file into another. Says whether all of it is there.
    #[inline(never)]
    fn goes_over(&mut self, store: &mut Store, cards: Cards<'_>) -> Result<bool, Halt> {
        let mut piece = [0; PIECE];
        let room = (self.count - self.done).min(PIECE as u64) as usize;
        let read = store.read(self.file, 0, &mut piece[..room], cards)?;
        store.write(self.other, &piece[..read], cards)?;
        store.get(self.file)?.at += read as u64;
        self.done += read as u64;
        if read < room { Err(Why::EndsBefore.into()) } else { Ok(self.done == self.count) }
    }

    #[inline(never)]
    fn lists(&mut self, store: &mut Store, values: &mut dyn Values, cards: Cards<'_>) -> Result<bool, Halt> {
        let folder = &self.places[0];
        let list = match self.made {
            Some(made) => values.read_as::<List>(made).ok_or(Fault::Busy)?,
            None => values.new_list()?,
        };
        self.made = Some(list.into());
        let mut names = Written::<NAMES>::default();
        let mut found = [None; ENTRIES];
        let mut count = 0;
        let mut each = |listed: oxiflipper_ports::Listed<'_>| {
            // Nothing opens one with such a name.
            if listed.is_cut {
                return ControlFlow::Continue(());
            }
            let start = names.as_str().len();
            let end = start + listed.name.len();
            let Some(place) = found.get_mut(count).filter(|_| end <= NAMES) else {
                return ControlFlow::Break(());
            };
            _ = names.push_all(listed.name);
            *place = Some((start, end, listed.info));
            count += 1;
            ControlFlow::Continue(())
        };
        let rest = store.list(folder, self.next, &mut each, cards)?;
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
        self.next = rest.unwrap_or(self.next);
        Ok(rest.is_none())
    }

    /// Looks whether the next name is free.
    #[inline(never)]
    fn names(&mut self, store: &mut Store, values: &mut dyn Values, cards: Cards<'_>) -> Result<bool, Halt> {
        let [folder, place] = &mut self.places;
        let (name, end): (Text, Text) = (values.argument(1)?, values.argument(2)?);
        let (name, end) = (utf8(values.text(name)), utf8(values.text(end)));
        let mut digits = Written::<20>::default();
        let mut most = values.argument::<u32>(3)? as usize;
        if self.done > 0 {
            _ = digits.push_number(self.done);
            most = most.saturating_sub(digits.as_str().len());
        } else {
            most = name.len();
        }
        // What is too long is cut before the number, so that the name that comes is one that nothing has. When there is no
        // room for one letter, it is not cut.
        let name = if most == 0 { name } else { name.get(..name.floor_char_boundary(most)).unwrap_or(name) };
        let pieces = [name, digits.as_str(), end];
        place.clone_from(folder);
        place.goes_into(&pieces)?;
        place.path()?;
        if store.look(place, cards)?.is_some() {
            self.done += 1;
            return Ok(false);
        }
        let (start, end) = (place.as_str().len() - end.len() - digits.as_str().len() - name.len(), end.len());
        let named = place.as_str().get(start..place.as_str().len() - end).unwrap_or_default();
        self.made = Some(values.new_text(named.as_bytes())?);
        Ok(true)
    }
}

/// What a script wants to write.
fn given_bytes(values: &dyn Values) -> Result<&[u8], Fault> {
    let given = values.given(0).unwrap_or(Value::UNDEFINED);
    if let Some(text) = values.read_as::<Text>(given) {
        return Ok(values.text(text));
    }
    values.argument::<Bytes>(0).map(|bytes| values.bytes(bytes))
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
