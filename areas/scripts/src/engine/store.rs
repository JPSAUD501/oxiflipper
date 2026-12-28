// SPDX-License-Identifier: GPL-3.0-only

//! The files that a script has open, and what is done with those of the card and of a disk image. What the functions of the
//! script are, is in [`storage`](super::storage).
//!
//! - **Each call here does a part of the work,** and changes what is kept only after the card did it. So it can be dropped
//!   at any point, and is done again when the script goes on.
//! - **Nothing of the card is needed while a script is paused.** A file is opened again by its path, also after the card was
//!   out.
//! - **A file that takes the place of another one is written beside it.** The one that was there stays until the script
//!   closes the new one.

use core::cell::Cell;

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Clock, Files, Images, Path, Slot, Stop};
use oxiflipper_storage::{BLOCK, Error, File, Info, Space, Stamp};
use oxiflipper_trash::{Between, Put, Seen, Walk, Watch, Who, clear, copy, make_way, measure, put, room};

use super::Ports;
use super::paths::{BESIDE, On, Where};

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
    BeforeStart,
    EndsBefore,
}

impl From<Error> for Why {
    fn from(error: Error) -> Self {
        Self::Card(error)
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
            Self::BeforeStart => "There is nothing before the start of a file",
            Self::EndsBefore => "The file ends before that",
        }
    }
}

/// What the files are on, for one part of a work.
pub struct Cards<'c> {
    pub card: Files<'c>,
    pub images: &'c dyn Images,
    pub clock: &'c dyn Clock,
    /// Of the script, for the trash.
    pub name: Text<32>,
}

impl<'c> Cards<'c> {
    pub fn new(ports: &'c mut Ports<'_>, script: &Text<32>) -> Self {
        Self { card: ports.files.again(), images: ports.images, clock: ports.clock, name: script.clone() }
    }

    fn of(&mut self, on: On) -> Files<'_> {
        match on {
            On::Card => self.card.again(),
            On::Image => Files::new(self.images),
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

/// How many files a script can have open, and by how many bits the number of one is more than its place.
const OPEN: usize = 6;
const PLACES: u32 = 3;

/// How much goes over in one part.
pub const PIECE: usize = 512;

/// How far a file grows in one part.
const GROWS: u64 = 16 * 1024;

/// How many of the things that a script made are known. What is not known goes to the trash.
const MADE: usize = 32;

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
    Where::on_card(Line::from_format(format_args!("{BESIDE}/{at}")))
}

/// A path as a number. Two paths with one number are less likely than a card that fails.
fn number(place: &Where) -> u64 {
    let start = 0xcbf2_9ce4_8422_2325 ^ place.on as u64;
    let letters = place.as_str().bytes().map(|byte| byte.to_ascii_lowercase());
    letters.fold(start, |number, byte| (number ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

const FOLDER: Info =
    Info { is_folder: true, is_read_only: false, is_hidden: false, size: 0, modified: Stamp::EARLIEST };

impl Store {
    pub const fn new() -> Self {
        Self {
            open: [const { None }; OPEN],
            opened: 0,
            image: None,
            is_mounted: false,
            is_here: false,
            made: [0; MADE],
            count: 0,
            is_swept: false,
        }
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
    pub fn is_in_use(&self, place: &Where, changes: bool) -> bool {
        let is_at = |one: &Where| one.is(place) || one.is_inside(place);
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

    /// Whether a file has to be closed that no script has any more.
    pub fn has_left(&self) -> bool {
        self.open.iter().flatten().any(|one| one.is_left)
    }

    /// Closes the next one of those.
    pub async fn close_left(&mut self, cards: &mut Cards<'_>) {
        let left = self.open.iter().position(|one| one.as_ref().is_some_and(|one| one.is_left));
        if let Some(at) = left {
            // Nobody is there to try it again.
            _ = self.put_in_place(at as u8, &mut true, cards).await;
            self.open[at] = None;
        }
    }

    // What the script made.

    fn is_made(&self, place: &Where) -> bool {
        let is_known = |place: &Where| self.made[..self.count].contains(&number(place));
        place.on == On::Image || is_known(place) || place.around().any(|folder| is_known(&folder))
    }

    pub fn made(&mut self, place: &Where) {
        self.unmade(place);
        if self.count == MADE {
            self.made.rotate_left(1);
            self.count -= 1;
        }
        self.made[self.count] = number(place);
        self.count += 1;
    }

    fn unmade(&mut self, place: &Where) {
        if let Some(at) = self.made[..self.count].iter().position(|one| *one == number(place)) {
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
    async fn reach(&mut self, on: On, cards: &mut Cards<'_>) -> Result<(), Why> {
        if on == On::Card || self.is_here {
            return Ok(());
        }
        let image = self.image.as_ref().filter(|_| self.is_mounted).ok_or(Why::NoImage)?;
        cards.images.put(image.path()?);
        Slot::new(cards.images).mount().await.map_err(|error| match error {
            Error::Gone => Why::Card(error),
            _ => Why::BadImage,
        })?;
        self.is_here = true;
        Ok(())
    }

    /// Takes a file as the image.
    pub async fn init(&mut self, place: &Where, cards: &mut Cards<'_>) -> Result<(), Why> {
        let info = self.look(place, cards).await?.ok_or(Error::NotFound)?;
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

    pub async fn mount(&mut self, cards: &mut Cards<'_>) -> Result<(), Why> {
        self.is_mounted = true;
        let done = self.reach(On::Image, cards).await;
        self.is_mounted = done.is_ok();
        done
    }

    /// Closes the image with all that was written.
    pub async fn quit(&mut self, cards: &mut Cards<'_>) -> Result<(), Why> {
        let done = self.rests(cards).await;
        for one in &mut self.open {
            _ = one.take_if(|one| one.place.on == On::Image);
        }
        (self.image, self.is_mounted) = (None, false);
        done
    }

    /// The job is over, so somebody else can have the slot of the image. The next one opens it again.
    pub async fn rests(&mut self, cards: &mut Cards<'_>) -> Result<(), Why> {
        if core::mem::take(&mut self.is_here) {
            Slot::new(cards.images).unmount().await?;
        }
        Ok(())
    }

    // Open files.

    /// Does something with an open file. One that the card does not know any more is opened again.
    async fn with<T>(
        &mut self,
        at: u8,
        cards: &mut Cards<'_>,
        mut work: impl AsyncFnMut(&mut Files<'_>, &mut File) -> Result<T, Error>,
    ) -> Result<T, Why> {
        let mut is_again = false;
        loop {
            let on = self.get(at)?.place.on;
            self.reach(on, cards).await?;
            let mut files = cards.of(on);
            let one = self.get(at)?;
            // It comes back when the card did what it was asked, and what was dropped halfway is opened again.
            let mut file = match one.file.take() {
                Some(file) => file,
                None => {
                    let place = if one.is_beside { beside(at) } else { one.place.clone() };
                    let file = files.open(place.path()?).await?;
                    let is_it = if one.access.writes { file.size() >= one.at } else { file.size() == one.size };
                    if !is_it {
                        return Err(Error::Changed.into());
                    }
                    one.size = file.size();
                    file
                }
            };
            match work(&mut files, &mut file).await {
                Ok(done) => {
                    one.file = Some(file);
                    return Ok(done);
                }
                Err(Error::Changed) if !is_again => is_again = true,
                Err(error) => {
                    // An image is open for as long as its card is in.
                    self.is_here &= error != Error::Gone;
                    return Err(error.into());
                }
            }
        }
    }

    /// Opens a file and gives its place. `is_tried` says that this was begun before.
    pub async fn open(
        &mut self,
        place: &Where,
        access: Access,
        how: How,
        is_tried: &mut bool,
        cards: &mut Cards<'_>,
    ) -> Result<u8, Why> {
        let at = self.open.iter().position(Option::is_none).ok_or(Why::TooManyOpen)?;
        let info = self.look(place, cards).await?;
        let empties = how == How::Emptied;
        let is_beside = empties && place.on == On::Card && info.is_some_and(|info| info.size > 0);
        let file = match info {
            Some(info) if info.is_folder => return Err(Error::IsAFolder.into()),
            Some(_) if how == How::New && !*is_tried => return Err(Error::Exists.into()),
            Some(info) if info.is_read_only && (access.writes || empties) => return Err(Error::Protected.into()),
            Some(_) if is_beside => self.new_beside(at as u8, cards).await?,
            Some(_) => {
                let mut files = cards.of(place.on);
                let mut file = files.open(place.path()?).await?;
                if empties {
                    files.shorten(&mut file, 0).await?;
                }
                file
            }
            None if how == How::Existing => return Err(Error::NotFound.into()),
            None => {
                *is_tried = true;
                self.make_root(place, cards).await?;
                cards.of(place.on).create(place.path()?).await?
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

    async fn new_beside(&mut self, at: u8, cards: &mut Cards<'_>) -> Result<File, Why> {
        if !self.is_swept {
            ignore(Error::NotFound, clear(&mut cards.card, BESIDE, &mut |_| {}).await)?;
            self.is_swept = true;
        }
        ignore(Error::Exists, cards.card.make_folder(Path::named(BESIDE)?).await)?;
        let place = beside(at);
        ignore(Error::NotFound, cards.card.delete(place.path()?).await)?;
        Ok(cards.card.create(place.path()?).await?)
    }

    /// Closes a file, which takes the place of the one before if there was one. When that does not work, it stays open.
    pub async fn put_in_place(&mut self, at: u8, is_tried: &mut bool, cards: &mut Cards<'_>) -> Result<(), Why> {
        let one = self.get(at)?;
        if one.is_beside {
            let was_tried = core::mem::replace(is_tried, true);
            match cards.card.replace(beside(at).path()?, one.place.path()?).await {
                Err(Error::NotFound) if was_tried => {}
                done => done?,
            }
        }
        self.open[usize::from(at)] = None;
        Ok(())
    }

    /// Reads from where the file is, and does not move it.
    pub async fn read(&mut self, at: u8, after: u64, into: &mut [u8], cards: &mut Cards<'_>) -> Result<usize, Why> {
        let from = self.get(at)?.at + after;
        self.with(at, cards, async |files, file| files.read(file, from, into).await).await
    }

    /// Writes where the file is, and moves it.
    pub async fn write(&mut self, at: u8, bytes: &[u8], cards: &mut Cards<'_>) -> Result<(), Why> {
        let to = self.get(at)?.at;
        self.with(at, cards, async |files, file| files.write(file, to, bytes).await).await?;
        let one = self.get(at)?;
        one.at = to + bytes.len() as u64;
        one.size = one.size.max(one.at);
        Ok(())
    }

    /// Makes a file longer, up to this size at most. What is new in it is zeros.
    pub async fn grow(&mut self, at: u8, to: u64, cards: &mut Cards<'_>) -> Result<bool, Why> {
        let next = to.min(self.get(at)?.size + GROWS);
        if next > self.get(at)?.size {
            self.with(at, cards, async |files, file| files.write(file, next - 1, &[0]).await).await?;
            self.get(at)?.size = next;
        }
        let one = self.get(at)?;
        if one.size >= to {
            one.at = to;
        }
        Ok(one.size >= to)
    }

    /// Ends a file where it is.
    pub async fn cut(&mut self, at: u8, cards: &mut Cards<'_>) -> Result<(), Why> {
        let size = self.get(at)?.at;
        self.with(at, cards, async |files, file| files.shorten(file, size).await).await?;
        self.get(at)?.size = size;
        Ok(())
    }

    // Files by their names.

    /// What is at a place, if there is something.
    pub async fn look(&mut self, place: &Where, cards: &mut Cards<'_>) -> Result<Option<Info>, Why> {
        self.reach(place.on, cards).await?;
        if place.is_root() {
            return Ok(Some(FOLDER));
        }
        match cards.of(place.on).stat(place.path()?).await {
            Ok(mut info) => {
                // The script sees the file that it writes.
                let written = self.open.iter().flatten().find(|one| one.access.writes && one.place.is(place));
                info.size = written.map_or(info.size, |one| one.size);
                Ok(Some(info))
            }
            Err(Error::NotFound | Error::NotAFolder) => Ok(None),
            Err(error) => Err(self.failed(error)),
        }
    }

    fn failed(&mut self, error: Error) -> Why {
        self.is_here &= error != Error::Gone;
        error.into()
    }

    /// Momentum makes these folders as soon as somebody uses their short names.
    async fn make_root(&mut self, place: &Where, cards: &mut Cards<'_>) -> Result<(), Why> {
        match place.own_root() {
            Some(root) => Ok(make_way(&mut cards.card, root).await?),
            None => Ok(()),
        }
    }

    pub async fn make_folder(&mut self, place: &Where, cards: &mut Cards<'_>) -> Result<(), Why> {
        match self.look(place, cards).await? {
            Some(info) if info.is_folder => return Ok(()),
            Some(_) => return Err(Error::Exists.into()),
            None => {}
        }
        self.make_root(place, cards).await?;
        ignore(Error::Exists, cards.of(place.on).make_folder(place.path()?).await)?;
        self.made(place);
        Ok(())
    }

    /// Lists what is in a folder from here on, for as long as `each` wants more.
    pub async fn list(
        &mut self,
        folder: &Where,
        from: oxiflipper_storage::Place,
        each: impl FnMut(oxiflipper_ports::Listed<'_>) -> core::ops::ControlFlow<()>,
        cards: &mut Cards<'_>,
    ) -> Result<Option<oxiflipper_storage::Place>, Why> {
        self.reach(folder.on, cards).await?;
        let next = cards.of(folder.on).list(folder.path()?, from, each).await;
        next.map_err(|error| self.failed(error))
    }

    /// Takes a thing away. What the script made is gone then, and what is not its own is in the trash.
    pub async fn remove(&mut self, place: &Where, with_all: bool, cards: &mut Cards<'_>) -> Result<(), Why> {
        let Some(info) = self.look(place, cards).await? else { return Ok(()) };
        let is_made = self.is_made(place);
        let (path, clock) = (place.as_str(), cards.clock);
        let who = Who::Program(cards.name.clone());
        let mut files = cards.of(place.on);
        if info.is_folder && !with_all || is_made && !info.is_folder {
            files.delete(place.path()?).await?;
        } else if is_made {
            clear(&mut files, path, &mut |_| {}).await?;
        } else {
            let bytes = if info.is_folder { measure(&mut files, path, &mut |_| {}).await?.bytes } else { info.size };
            let space = files.slot().space().await?;
            let thing = Put { path, parts: &[], who: &who, when: clock.date(), bytes, favorite: None, with: None };
            put(&mut files, thing, room(space.total)).await.map_err(|error| match error {
                Error::TooLarge => Why::TooBigForTrash,
                error => error.into(),
            })?;
        }
        self.unmade(place);
        Ok(())
    }

    /// Gives a thing another name or another place. A file takes the place of a file that is there.
    pub async fn rename(
        &mut self,
        from: &Where,
        to: &Where,
        is_tried: &mut bool,
        cards: &mut Cards<'_>,
    ) -> Result<(), Why> {
        let info = match self.look(from, cards).await? {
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
        let there = if from.is(to) { None } else { self.look(to, cards).await? };
        if there.is_some_and(|there| there.is_folder || info.is_folder) {
            return Err(Error::Exists.into());
        }
        self.make_root(to, cards).await?;
        *is_tried = true;
        let mut files = cards.of(from.on);
        match there {
            Some(_) => files.replace(from.path()?, to.path()?).await?,
            None => files.rename(from.path()?, to.path()?).await?,
        }
        self.moved(from, to);
        Ok(())
    }

    /// Copies a file, or a folder with all that is in it. It is done as well when the same file is there already.
    pub async fn copy(
        &mut self,
        from: &Where,
        to: &Where,
        is_tried: &mut bool,
        cards: &mut Cards<'_>,
    ) -> Result<(), Why> {
        let info = self.look(from, cards).await?.ok_or(Error::NotFound)?;
        let there = self.look(to, cards).await?;
        let is_one_disk = from.on == to.on;
        match there {
            // It only gets there as a whole.
            Some(_) if *is_tried && is_one_disk => {
                self.made(to);
                return Ok(());
            }
            Some(there) if !*is_tried => {
                let can_be_same = !info.is_folder && !there.is_folder && info.size == there.size;
                let is_same = can_be_same && is_same_file(from, to, cards).await?;
                return if is_same { Ok(()) } else { Err(Error::Exists.into()) };
            }
            _ => {}
        }
        self.make_root(to, cards).await?;
        *is_tried = true;
        if is_one_disk {
            let (stop, has_begun) = (Stop::new(), Cell::new(false));
            let watch = Watch { stop: &stop, each: &mut |_| {}, has_begun: &has_begun };
            let mut files = cards.of(from.on);
            copy(Between::One(&mut files), from.as_str(), to.as_str(), &[], None, watch).await?;
        } else {
            // Half of one can be there from the time before.
            ignore(Error::NotFound, clear(&mut cards.of(to.on), to.as_str(), &mut |_| {}).await)?;
            if let Err(error) = copy_over(from, to, info, cards).await {
                _ = clear(&mut cards.of(to.on), to.as_str(), &mut |_| {}).await;
                return Err(self.failed(error));
            }
        }
        self.made(to);
        Ok(())
    }

    pub async fn space(&mut self, on: On, cards: &mut Cards<'_>) -> Result<Space, Why> {
        self.reach(on, cards).await?;
        let space = cards.of(on).slot().space().await;
        space.map_err(|error| self.failed(error))
    }

    /// The script is over, and its files are closed. One that failed, or that stopped in the middle of what it wrote, leaves
    /// each file as it was that a new one was going to replace.
    pub async fn end(&mut self, has_failed: bool, half: Option<u8>, cards: &mut Cards<'_>) {
        for at in 0..OPEN as u8 {
            if self.close(at) || self.get(at).is_err() {
                continue;
            }
            if has_failed || half == Some(at) || self.put_in_place(at, &mut false, cards).await.is_err() {
                if let Ok(path) = beside(at).path() {
                    _ = cards.card.delete(path).await;
                }
                self.open[usize::from(at)] = None;
            }
        }
        if self.is_swept
            && let Ok(folder) = Path::named(BESIDE)
        {
            _ = cards.card.delete(folder).await;
        }
        _ = self.quit(cards).await;
    }
}

/// Leaves out one error that is none here.
fn ignore(what: Error, result: Result<(), Error>) -> Result<(), Error> {
    result.or_else(|error| if error == what { Ok(()) } else { Err(error) })
}

/// Whether two files of the same size have the same bytes.
async fn is_same_file(from: &Where, to: &Where, cards: &mut Cards<'_>) -> Result<bool, Error> {
    let mut one = cards.of(from.on).open(from.path()?).await?;
    let mut other = cards.of(to.on).open(to.path()?).await?;
    let (mut mine, mut theirs, mut at) = ([0; PIECE / 2], [0; PIECE / 2], 0);
    loop {
        let count = cards.of(from.on).read(&mut one, at, &mut mine).await?;
        if cards.of(to.on).read(&mut other, at, &mut theirs).await? != count || mine[..count] != theirs[..count] {
            return Ok(false);
        }
        if count < mine.len() {
            return Ok(true);
        }
        at += count as u64;
    }
}

/// Copies between the card and the image.
async fn copy_over(from: &Where, to: &Where, info: Info, cards: &mut Cards<'_>) -> Result<(), Error> {
    if !info.is_folder {
        return copy_file(from.on, from.as_str(), to.on, to.as_str(), cards).await;
    }
    cards.of(to.on).make_folder(to.path()?).await?;
    let mut walk = Walk::new(Line::of(from.as_str()));
    while let Some(seen) = walk.next(&mut cards.of(from.on)).await? {
        let rest = walk.path().get(from.as_str().len()..).unwrap_or_default();
        let place = Line::from_format(format_args!("{}{rest}", to.as_str()));
        if place.as_str().len() != to.as_str().len() + rest.len() {
            return Err(Error::BadName);
        }
        match seen {
            Seen::Left => {}
            Seen::TooLong(_) => return Err(Error::BadName),
            Seen::Folder(_) => cards.of(to.on).make_folder(Path::named(place.as_str())?).await?,
            Seen::File(_) => copy_file(from.on, walk.path(), to.on, place.as_str(), cards).await?,
        }
    }
    Ok(())
}

async fn copy_file(from: On, path: &str, to: On, place: &str, cards: &mut Cards<'_>) -> Result<(), Error> {
    let mut old = cards.of(from).open(Path::named(path)?).await?;
    let mut new = cards.of(to).create(Path::named(place)?).await?;
    let mut at = 0;
    let mut piece = [0; PIECE];
    loop {
        let count = cards.of(from).read(&mut old, at, &mut piece).await?;
        if count == 0 {
            return Ok(());
        }
        cards.of(to).write(&mut new, at, &piece[..count]).await?;
        at += count as u64;
    }
}
