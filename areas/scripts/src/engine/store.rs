// SPDX-License-Identifier: GPL-3.0-only

//! The files that a script has open, and what is done with those of the card and of a disk image. What the functions of the
//! script are, is in [`storage`](super::storage).
//!
//! - **Each call here does a part of the work,** and changes what is kept only after the card did it. So it can fail at any
//!   point where it waits, and is done again when the script goes on.
//! - **Nothing of the card is needed while a script is paused.** A file is opened again by its path, also after the card was
//!   out.
//! - **A file that takes the place of another one is written beside it.** The one that was there stays until the script
//!   closes the new one.

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Card, Clock, Images, Missed, Path, PlainFiles, Stand, Stop, Stopped, but};
use oxiflipper_storage::{BLOCK, Error, File, Info, Space, Stamp};
use oxiflipper_trash::plain::{Gone, Ways, clear, copy, make_way, put, weigh};
use oxiflipper_trash::{Who, room};

use super::Ports;
use super::paths::{BESIDE, On, Paths, Where};

/// Why something did not work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Card(Error),
    NotWhole,
    Secret,
    InUse,
    Closed,
    NotToRead,
    NotToWrite,
    TooManyOpen,
    TooBigForTrash,
    OtherDisk,
    NoImage,
    HasImage,
    BadImage,
    /// Nobody made room for one.
    HiddenImage,
    BeforeStart,
    EndsBefore,
    /// Nothing did: the job has to stop.
    Stopped,
}

impl From<Stopped> for Why {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

impl From<Error> for Why {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

impl From<Missed> for Why {
    fn from(missed: Missed) -> Self {
        match missed {
            Missed::Stopped => Self::Stopped,
            Missed::Card(error) => Self::Card(error),
        }
    }
}

impl Why {
    /// What a script finds in `storage.lastError`. It is for who writes the script, as the messages of the engine are.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Card(error) => match error {
                Error::Gone => "There is no SD card. Put one in",
                Error::Damaged | Error::Unknown | Error::Corrupt => "The SD card cannot be read. Try it in a computer",
                Error::Full => "The SD card is full. Delete something first",
                Error::FolderFull => "This folder is full. Use another one",
                Error::BadName => "No file can have this path. Use a shorter one, without any of \\ : * ? \" < > |",
                Error::NotFound => "There is nothing with this name",
                Error::Exists => "Something has this name already. Use another one",
                Error::NoLog => "OXIFLIP.LOG on the SD card is in the way. Delete it",
                Error::NotAFolder => "This is a file. Use openFile",
                Error::IsAFolder => "This is a folder. Use readDirectory",
                Error::NotEmpty => "Something is in this folder. Use rmrf",
                Error::Protected => "This can only be read. Use another one",
                Error::Locked => "The SD card is locked. Move its small switch",
                Error::Inside => "A folder cannot go into itself. Use another place",
                Error::TooLarge => "No file on this card can be so long. Use a second one",
                Error::InUse | Error::Unfinished => "Something else has the SD card for too long. Try again",
                Error::Changed => "The file is not what it was. Open it again",
            },
            Self::NotWhole => "The path has to begin with /ext",
            Self::Secret => "Keys of the person are in here, so scripts stay out. Use another place",
            Self::InUse => "This file is open. Close it first",
            Self::Closed => "The file is closed. Open it again",
            Self::NotToRead => "The file is open to write. Open it with r or rw",
            Self::NotToWrite => "The file is open to read. Open it with w or rw",
            Self::TooManyOpen => "Too many files are open. Close one first",
            Self::TooBigForTrash => "This is too big for the trash. The person can delete it in Files",
            Self::OtherDisk => "This is on another disk. Use copy, and then remove",
            Self::NoImage => "No disk image is there. Call virtualInit and virtualMount first",
            Self::HasImage => "There is a disk image already. Call virtualQuit first",
            Self::BadImage => "This is no disk image that can be used",
            Self::HiddenImage => "The script itself has to call virtualMount, and not a file that it loads",
            Self::BeforeStart => "There is nothing before the start of a file",
            Self::EndsBefore => "The file ends before that",
            Self::Stopped => "",
        }
    }
}

/// What the files are on, for one part of a work.
#[derive(Clone, Copy)]
pub struct Cards<'c> {
    pub card: PlainFiles<'c>,
    pub images: Option<&'c dyn Images>,
    pub clock: &'c dyn Clock,
    pub paths: &'c dyn Paths,
    /// Of the script, for the trash.
    pub name: &'c str,
}

impl<'c> Cards<'c> {
    pub fn new(ports: &'c mut Ports<'_>, script: &'c str) -> Self {
        let here = ports.here;
        Self::at(here, ports, script)
    }

    /// The same for code that stands somewhere else.
    pub fn at(here: Stand<'c>, ports: &'c mut Ports<'_>, script: &'c str) -> Self {
        let Ports { images, clock, paths, files, .. } = ports;
        Self { images: *images, clock: *clock, paths: *paths, card: files.at(here), name: script }
    }

    /// The same for what is done also when the job has to stop.
    pub const fn until(self, stop: &'c Stop) -> Self {
        Self { card: self.card.with(stop), ..self }
    }

    /// What is asked of an image is only asked once one is [there](Store::reach).
    fn of(self, on: On) -> PlainFiles<'c> {
        match (on, self.images) {
            (On::Image, Some(images)) => PlainFiles::new(images as &dyn Card, self.card.here()),
            _ => self.card,
        }
    }
}

/// How a script opens a file, when it is there and when it is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    Existing,
    Always,
    Append,
    New,
    /// What was in it goes.
    Emptied,
}

/// What a script says that it does with a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Access {
    pub reads: bool,
    pub writes: bool,
}

/// A file that a script has open.
pub struct Open {
    place: Where,
    number: u32,
    /// None when it has to be opened again.
    file: Option<File>,
    pub at: u64,
    pub size: u64,
    pub access: Access,
    /// It is in [`BESIDE`], and takes its place when it is closed.
    is_beside: bool,
    /// No script can close it any more.
    is_left: bool,
}

/// What is done with an open file, from a place in it.
enum Act<'b> {
    Read(u64, &'b mut [u8]),
    Write(u64, &'b [u8]),
    Shorten(u64),
}

/// How many files a script can have open, and by how many bits the number of one is more than its place.
const OPEN: usize = 6;
const PLACES: u32 = 3;

/// How much goes over in one part.
pub const PIECE: usize = 512;

/// How far a file grows in one part.
const GROWS: u64 = 16 * 1024;

/// How many of the things that a script made are known. What is not known goes to the trash.
const MADE: usize = 32;

#[derive(Default)]
pub struct Store {
    open: [Option<Open>; OPEN],
    /// How many there were.
    opened: u32,
    image: Option<Where>,
    /// The script called `virtualMount`.
    is_mounted: bool,
    /// This job has the image open.
    is_here: bool,
    /// The paths that the script made, as numbers.
    made: [u64; MADE],
    count: usize,
    /// What another script left in [`BESIDE`] is gone.
    is_swept: bool,
}

/// Where a file is that takes the place of another one.
fn beside(at: u8) -> Where {
    let mut path = Line::of(BESIDE);
    _ = path.push('/') && path.push_number(at.into());
    Where::on_card(path)
}

/// A path as a number. Two paths with one number are less likely than a card that fails.
pub fn number(place: &Where) -> u64 {
    let start = 0xcbf2_9ce4_8422_2325 ^ place.on as u64;
    let letters = place.as_str().bytes().map(|byte| byte.to_ascii_lowercase());
    letters.fold(start, |number, byte| (number ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

const FOLDER: Info =
    Info { is_folder: true, is_read_only: false, is_hidden: false, size: 0, modified: Stamp::EARLIEST };

impl Open {
    /// Opens what the card does not know any more, if it is still what the script left.
    #[inline(never)]
    fn opens(&mut self, at: u8, files: PlainFiles<'_>) -> Result<File, Why> {
        let place = if self.is_beside { beside(at) } else { self.place.clone() };
        let file = files.open(place.path()?)?;
        let is_it = if self.access.writes { file.size() >= self.at } else { file.size() == self.size };
        if !is_it {
            return Err(Error::Changed.into());
        }
        self.size = file.size();
        Ok(file)
    }
}

impl Store {
    /// Another script has it.
    pub fn begin(&mut self) {
        self.open.fill_with(|| None);
        (self.opened, self.image, self.count) = (0, None, 0);
        (self.is_mounted, self.is_here, self.is_swept) = (false, false, false);
    }

    // What is open.

    /// The place of the file that a script has by this number, for as long as it is open.
    pub fn find(&self, number: u32) -> Option<u8> {
        let is_it = |one: &Option<Open>| one.as_ref().is_some_and(|one| one.number == number && !one.is_left);
        self.open.iter().position(is_it).map(|at| at as u8)
    }

    pub fn number(&self, at: u8) -> Option<u32> {
        Some(self.open.get(usize::from(at))?.as_ref()?.number)
    }

    pub fn get(&mut self, at: u8) -> Result<&mut Open, Why> {
        self.open.get_mut(usize::from(at)).and_then(Option::as_mut).ok_or(Why::Closed)
    }

    pub fn has_place(&self) -> bool {
        self.open.iter().any(Option::is_none)
    }

    /// Whether something is open that this would spoil: a file that is written, or any when this changes something.
    pub fn is_in_use(&self, place: &Where, changes: bool, paths: &dyn Paths) -> bool {
        let is_at = |one: &Where| paths.is(one, place) || paths.is_inside(one, place);
        self.image.as_ref().is_some_and(is_at)
            || self.open.iter().flatten().any(|one| (changes || one.access.writes) && is_at(&one.place))
    }

    /// Closes a file that needs nothing for that. Says whether it was one.
    pub fn close(&mut self, at: u8) -> bool {
        let place = self.open.get_mut(usize::from(at));
        place.is_some_and(|place| place.take_if(|one| !one.is_beside).is_some())
    }

    /// No script reaches the file with this number any more.
    pub fn gone(&mut self, number: u32) {
        if let Some(at) = self.find(number)
            && !self.close(at)
            && let Ok(one) = self.get(at)
        {
            one.is_left = true;
        }
    }

    /// Whether something of it is on the card that the script does not want there when it is over.
    pub const fn has_to_end(&self) -> bool {
        self.is_swept
    }

    /// Whether a file has to be closed that no script has any more.
    pub fn has_left(&self) -> bool {
        self.open.iter().flatten().any(|one| one.is_left)
    }

    /// Closes the next one of those.
    pub fn close_left(&mut self, cards: Cards<'_>) {
        let left = self.open.iter().position(|one| one.as_ref().is_some_and(|one| one.is_left));
        if let Some(at) = left {
            // Nobody is there to try it again.
            _ = self.put_in_place(at as u8, &mut true, cards);
            self.open[at] = None;
        }
    }

    // What the script made.

    fn is_made(&self, place: &Where) -> bool {
        let is_known = |place: &Where| self.made[..self.count].contains(&number(place));
        place.on == On::Image || is_known(place) || place.around().any(|folder| is_known(&folder))
    }

    fn made(&mut self, place: &Where) {
        self.add(number(place));
    }

    /// The script made what has this [`number`].
    pub fn add(&mut self, made: u64) {
        self.forget(made);
        if self.count == MADE {
            self.made.rotate_left(1);
            self.count -= 1;
        }
        self.made[self.count] = made;
        self.count += 1;
    }

    fn unmade(&mut self, place: &Where) {
        self.forget(number(place));
    }

    fn forget(&mut self, made: u64) {
        if let Some(at) = self.made[..self.count].iter().position(|one| *one == made) {
            self.made[at..self.count].rotate_left(1);
            self.count -= 1;
        }
    }

    /// The thing at the first place is at the second one now. Where something of the person goes, the folder is not only of
    /// the script any more.
    fn moved(&mut self, from: &Where, to: &Where) {
        if self.is_made(from) {
            self.made(to);
        } else {
            self.unmade(to);
            to.around().for_each(|folder| self.unmade(&folder));
        }
        self.unmade(from);
    }

    // The disk image.

    pub const fn has_image(&self) -> bool {
        self.image.is_some()
    }

    /// Sees to it that the files there can be asked for.
    fn reach(&mut self, on: On, cards: Cards<'_>) -> Result<(), Why> {
        if on == On::Card || self.is_here {
            return Ok(());
        }
        let image = self.image.as_ref().filter(|_| self.is_mounted).ok_or(Why::NoImage)?;
        cards.images.ok_or(Why::HiddenImage)?.put(image.path()?);
        cards.of(On::Image).mount().map_err(|missed| match missed {
            Missed::Stopped | Missed::Card(Error::Gone) => missed.into(),
            Missed::Card(_) => Why::BadImage,
        })?;
        self.is_here = true;
        Ok(())
    }

    /// Takes a file as the image.
    pub fn init(&mut self, place: &Where, cards: Cards<'_>) -> Result<(), Why> {
        let info = self.look(place, cards)?.ok_or(Error::NotFound)?;
        if info.is_folder {
            return Err(Error::IsAFolder.into());
        }
        if info.is_read_only {
            return Err(Error::Protected.into());
        }
        if place.on == On::Image || info.size == 0 || !info.size.is_multiple_of(BLOCK as u64) {
            return Err(Why::BadImage);
        }
        self.image = Some(place.clone());
        Ok(())
    }

    pub fn mount(&mut self, cards: Cards<'_>) -> Result<(), Why> {
        self.is_mounted = true;
        let done = self.reach(On::Image, cards);
        self.is_mounted = done.is_ok();
        done
    }

    /// Closes the image with all that was written.
    pub fn quit(&mut self, cards: Cards<'_>) -> Result<(), Why> {
        let done = self.rests(cards);
        for one in &mut self.open {
            _ = one.take_if(|one| one.place.on == On::Image);
        }
        (self.image, self.is_mounted) = (None, false);
        done
    }

    /// The job is over, so somebody else can have the slot of the image. The next one opens it again.
    pub fn rests(&mut self, cards: Cards<'_>) -> Result<(), Why> {
        if core::mem::take(&mut self.is_here) {
            cards.of(On::Image).unmount()?;
        }
        Ok(())
    }

    // Open files.

    /// Does something with an open file, and says how many bytes that was. One that the card does not know any more is opened
    /// again.
    fn with(&mut self, at: u8, cards: Cards<'_>, mut act: Act<'_>) -> Result<usize, Why> {
        let mut is_again = false;
        loop {
            let on = self.get(at)?.place.on;
            self.reach(on, cards)?;
            let files = cards.of(on);
            let one = self.get(at)?;
            // It comes back when the card did what it was asked, and what was stopped halfway is opened again.
            let mut file = match one.file.take() {
                Some(file) => file,
                None => one.opens(at, files)?,
            };
            let done = match &mut act {
                Act::Read(from, into) => files.read(&mut file, *from, into),
                Act::Write(to, bytes) => files.write(&mut file, *to, bytes).map(|()| bytes.len()),
                Act::Shorten(size) => files.shorten(&mut file, *size).map(|()| 0),
            };
            match done {
                Ok(done) => {
                    one.file = Some(file);
                    return Ok(done);
                }
                Err(Missed::Card(Error::Changed)) if !is_again => is_again = true,
                Err(missed) => return Err(self.failed(missed)),
            }
        }
    }

    /// Opens a file and gives its place. `is_tried` says that this was begun before.
    #[inline(never)]
    pub fn open(
        &mut self,
        place: &Where,
        access: Access,
        how: How,
        is_tried: &mut bool,
        cards: Cards<'_>,
    ) -> Result<u8, Why> {
        let at = self.open.iter().position(Option::is_none).ok_or(Why::TooManyOpen)?;
        let info = self.look(place, cards)?;
        let empties = how == How::Emptied;
        let is_beside = empties && place.on == On::Card && info.is_some_and(|info| info.size > 0);
        let file = match info {
            Some(info) if info.is_folder => return Err(Error::IsAFolder.into()),
            Some(_) if how == How::New && !*is_tried => return Err(Error::Exists.into()),
            Some(info) if info.is_read_only && (access.writes || empties) => return Err(Error::Protected.into()),
            Some(_) if is_beside => self.new_beside(at as u8, cards)?,
            Some(_) => {
                let files = cards.of(place.on);
                let mut file = files.open(place.path()?)?;
                if empties {
                    files.shorten(&mut file, 0)?;
                }
                file
            }
            None if how == How::Existing => return Err(Error::NotFound.into()),
            None => {
                *is_tried = true;
                self.make_root(place, cards)?;
                cards.of(place.on).create(place.path()?)?
            }
        };
        if *is_tried {
            self.made(place);
        }
        self.opened = self.opened.wrapping_add(1) % (1 << (25 - PLACES));
        let size = file.size();
        self.open[at] = Some(Open {
            place: place.clone(),
            number: self.opened << PLACES | at as u32,
            file: Some(file),
            at: if how == How::Append { size } else { 0 },
            size,
            access,
            is_beside,
            is_left: false,
        });
        Ok(at as u8)
    }

    fn new_beside(&mut self, at: u8, cards: Cards<'_>) -> Result<File, Why> {
        if !self.is_swept {
            for at in 0..OPEN as u8 {
                cards.card.delete(beside(at).path()?).or_else(but(Error::NotFound))?;
            }
            self.is_swept = true;
        }
        cards.card.make_folder(Path::named(BESIDE)?).or_else(but(Error::Exists))?;
        let place = beside(at);
        cards.card.delete(place.path()?).or_else(but(Error::NotFound))?;
        Ok(cards.card.create(place.path()?)?)
    }

    /// Closes a file, which takes the place of the one before if there was one. When that does not work, it stays open.
    pub fn put_in_place(&mut self, at: u8, is_tried: &mut bool, cards: Cards<'_>) -> Result<(), Why> {
        let one = self.get(at)?;
        if one.is_beside {
            let was_tried = core::mem::replace(is_tried, true);
            match cards.card.replace(beside(at).path()?, one.place.path()?) {
                Err(Missed::Card(Error::NotFound)) if was_tried => {}
                done => done?,
            }
        }
        self.open[usize::from(at)] = None;
        Ok(())
    }

    /// Reads from where the file is, and does not move it.
    pub fn read(&mut self, at: u8, after: u64, into: &mut [u8], cards: Cards<'_>) -> Result<usize, Why> {
        let from = self.get(at)?.at + after;
        self.with(at, cards, Act::Read(from, into))
    }

    /// Writes where the file is, and moves it.
    pub fn write(&mut self, at: u8, bytes: &[u8], cards: Cards<'_>) -> Result<(), Why> {
        let to = self.get(at)?.at;
        self.with(at, cards, Act::Write(to, bytes))?;
        let one = self.get(at)?;
        one.at = to + bytes.len() as u64;
        one.size = one.size.max(one.at);
        Ok(())
    }

    /// Makes a file longer, up to this size at most. What is new in it is zeros.
    pub fn grow(&mut self, at: u8, to: u64, cards: Cards<'_>) -> Result<bool, Why> {
        let next = to.min(self.get(at)?.size + GROWS);
        if next > self.get(at)?.size {
            self.with(at, cards, Act::Write(next - 1, &[0]))?;
            self.get(at)?.size = next;
        }
        let one = self.get(at)?;
        if one.size >= to {
            one.at = to;
        }
        Ok(one.size >= to)
    }

    /// Ends a file where it is.
    pub fn cut(&mut self, at: u8, cards: Cards<'_>) -> Result<(), Why> {
        let size = self.get(at)?.at;
        self.with(at, cards, Act::Shorten(size))?;
        self.get(at)?.size = size;
        Ok(())
    }

    // Files by their names.

    /// What is at a place, if there is something.
    pub fn look(&mut self, place: &Where, cards: Cards<'_>) -> Result<Option<Info>, Why> {
        self.reach(place.on, cards)?;
        if place.is_root() {
            return Ok(Some(FOLDER));
        }
        match cards.of(place.on).stat(place.path()?) {
            Ok(mut info) => {
                // The script sees the file that it writes.
                let written =
                    self.open.iter().flatten().find(|one| one.access.writes && cards.paths.is(&one.place, place));
                info.size = written.map_or(info.size, |one| one.size);
                Ok(Some(info))
            }
            Err(Missed::Card(Error::NotFound | Error::NotAFolder)) => Ok(None),
            Err(missed) => Err(self.failed(missed)),
        }
    }

    fn failed(&mut self, missed: Missed) -> Why {
        self.is_here &= missed != Missed::Card(Error::Gone);
        missed.into()
    }

    /// Momentum makes these folders as soon as somebody uses their short names.
    fn make_root(&mut self, place: &Where, cards: Cards<'_>) -> Result<(), Why> {
        match place.own_root() {
            Some(root) => Ok(make_way(cards.card, root)?),
            None => Ok(()),
        }
    }

    pub fn make_folder(&mut self, place: &Where, cards: Cards<'_>) -> Result<(), Why> {
        match self.look(place, cards)? {
            Some(info) if info.is_folder => return Ok(()),
            Some(_) => return Err(Error::Exists.into()),
            None => {}
        }
        self.make_root(place, cards)?;
        cards.of(place.on).make_folder(place.path()?).or_else(but(Error::Exists))?;
        self.made(place);
        Ok(())
    }

    /// Lists what is in a folder from here on, for as long as `each` wants more.
    pub fn list(
        &mut self,
        folder: &Where,
        from: oxiflipper_storage::Place,
        each: &mut dyn FnMut(oxiflipper_ports::Listed<'_>) -> core::ops::ControlFlow<()>,
        cards: Cards<'_>,
    ) -> Result<Option<oxiflipper_storage::Place>, Why> {
        self.reach(folder.on, cards)?;
        cards.of(folder.on).list(folder.path()?, from, each).map_err(|missed| self.failed(missed))
    }

    /// Takes a thing away for good, if that is what has to come of it: one that the script made, or a folder with nothing in
    /// it. False is for what somebody has to [`throw_away`](Self::throw_away).
    pub fn remove(&mut self, place: &Where, with_all: bool, cards: Cards<'_>) -> Result<bool, Why> {
        let Some(info) = self.look(place, cards)? else { return Ok(true) };
        let is_for_good = if info.is_folder { !with_all } else { self.is_made(place) };
        if is_for_good {
            cards.of(place.on).delete(place.path()?)?;
            self.unmade(place);
        }
        Ok(is_for_good)
    }

    /// Takes a thing away with all that is in it. What the script made is gone then, and what is not its own is in the
    /// trash.
    pub fn throw_away(&mut self, place: &Where, cards: Cards<'_>) -> Result<(), Why> {
        let Some(info) = self.look(place, cards)? else { return Ok(()) };
        let (path, files) = (place.as_str(), cards.of(place.on));
        if self.is_made(place) {
            clear(files, path)?;
        } else {
            let bytes = if info.is_folder { weigh(files, path)? } else { info.size };
            let who = Who::Program(Text::of(cards.name));
            let gone = Gone { path, with: None, who: &who, when: cards.clock.date(), bytes };
            put(files, gone, room(files.space()?.total)).map_err(|missed| match missed {
                Missed::Card(Error::TooLarge) => Why::TooBigForTrash,
                missed => missed.into(),
            })?;
        }
        self.unmade(place);
        Ok(())
    }

    /// Gives a thing another name or another place. A file takes the place of a file that is there.
    pub fn rename(&mut self, from: &Where, to: &Where, is_tried: &mut bool, cards: Cards<'_>) -> Result<(), Why> {
        let info = match self.look(from, cards)? {
            Some(info) => info,
            None if *is_tried => {
                self.moved(from, to);
                return Ok(());
            }
            None => return Err(Error::NotFound.into()),
        };
        if from == to {
            return if info.is_folder { Err(Error::Inside.into()) } else { Ok(()) };
        }
        let there = if cards.paths.is(from, to) { None } else { self.look(to, cards)? };
        if there.is_some_and(|there| there.is_folder || info.is_folder) {
            return Err(Error::Exists.into());
        }
        self.make_root(to, cards)?;
        *is_tried = true;
        let files = cards.of(from.on);
        match there {
            Some(_) => files.replace(from.path()?, to.path()?)?,
            None => files.rename(from.path()?, to.path()?)?,
        }
        self.moved(from, to);
        Ok(())
    }

    /// Copies a file, or a folder with all that is in it. It is done as well when the same file is there already.
    pub fn copy(&mut self, from: &Where, to: &Where, is_tried: &mut bool, cards: Cards<'_>) -> Result<(), Why> {
        let info = self.look(from, cards)?.ok_or(Error::NotFound)?;
        let there = self.look(to, cards)?;
        match there {
            // It only gets there as a whole.
            Some(_) if *is_tried => {
                self.made(to);
                return Ok(());
            }
            Some(there) => {
                let can_be_same = !info.is_folder && !there.is_folder && info.size == there.size;
                let is_same = can_be_same && is_same_file(from, to, cards)?;
                return if is_same { Ok(()) } else { Err(Error::Exists.into()) };
            }
            None => {}
        }
        self.make_root(to, cards)?;
        *is_tried = true;
        let ways = Ways { from: cards.of(from.on), to: cards.of(to.on), is_one: from.on == to.on };
        copy(ways, from.as_str(), to.as_str(), info.is_folder).map_err(|missed| self.failed(missed))?;
        self.made(to);
        Ok(())
    }

    pub fn space(&mut self, on: On, cards: Cards<'_>) -> Result<Space, Why> {
        self.reach(on, cards)?;
        cards.of(on).space().map_err(|missed| self.failed(missed))
    }

    /// The script is over, and its files are closed. One that failed, or that stopped in the middle of what it wrote, leaves
    /// each file as it was that a new one was going to replace.
    pub fn end(&mut self, has_failed: bool, half: Option<u8>, cards: Cards<'_>) {
        for at in 0..OPEN as u8 {
            if self.close(at) || self.get(at).is_err() {
                continue;
            }
            if has_failed || half == Some(at) || self.put_in_place(at, &mut false, cards).is_err() {
                if let Ok(path) = beside(at).path() {
                    _ = cards.card.delete(path);
                }
                self.open[usize::from(at)] = None;
            }
        }
        if self.is_swept
            && let Ok(folder) = Path::named(BESIDE)
        {
            _ = cards.card.delete(folder);
        }
        _ = self.quit(cards);
    }
}

/// Whether two files of the same size have the same bytes.
fn is_same_file(from: &Where, to: &Where, cards: Cards<'_>) -> Result<bool, Why> {
    let mut one = cards.of(from.on).open(from.path()?)?;
    let mut other = cards.of(to.on).open(to.path()?)?;
    let (mut mine, mut theirs, mut at) = ([0; PIECE / 2], [0; PIECE / 2], 0);
    loop {
        let count = cards.of(from.on).read(&mut one, at, &mut mine)?;
        if cards.of(to.on).read(&mut other, at, &mut theirs)? != count || mine[..count] != theirs[..count] {
            return Ok(false);
        }
        if count < mine.len() {
            return Ok(true);
        }
        at += count as u64;
    }
}
