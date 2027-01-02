// SPDX-License-Identifier: GPL-3.0-only

//! The shelves of the device with files that are in the flash, and the same shell with all code there, to compare. What an
//! area knows stays in memory.

use core::{cell::Cell, convert::Infallible, future::poll_fn, ops::Deref};

use oxiflipper_design::Line;
use oxiflipper_firmware_modules::{self as parts, Listed, Marked};
use oxiflipper_modules::{self as modules, Beside, Files, Source};
use oxiflipper_storage::Error;
use oxiflipper_ui::{BothBlocks, Front, Gate, Library, Memory, NotHere, PartId, Registry, Shape, Stays, Wanted};

use crate::{
    Stored,
    arena::Arena,
    loader::Loaded,
    made,
    rooms::{self, Erased, Room, Rooms, Shelves},
    slips::{Found, LentDisk, PathOfDisk, Work},
};

pub struct Store {
    pub arena: &'static Arena,
    pub shelves: Shelves,
    /// Without it, all code is that in flash.
    pub is_on_card: Cell<bool>,
    pub loads: Cell<u32>,
}

impl Store {
    pub const fn new(arena: &'static Arena) -> Self {
        let shelves = Shelves(modules::Store::new(arena, &made::MANIFEST), LentDisk::new());
        Self { arena, shelves, is_on_card: Cell::new(false), loads: Cell::new(0) }
    }

    pub async fn run(&self) -> Infallible {
        loop {
            let task = poll_fn(|cx| self.shelves.0.poll_task(cx)).await;
            self.shelves.0.does(task, &mut InFlash(&self.loads));
        }
    }

    /// A part that is there, for a work that it does.
    pub fn code(&self, area: &str, number: u8) -> Option<Loaded> {
        let file = Listed::file_of(area, number).filter(|_| self.is_on_card.get())?;
        self.shelves.0.code_here(self.shelves.0.find(file)?)
    }

    pub fn is_here(&self, file: &str) -> bool {
        self.shelves.0.find(file).and_then(|part| self.shelves.0.code_here(part)).is_some()
    }
}

struct InFlash<'s>(&'s Cell<u32>);

impl Files for InFlash<'_> {
    type Error = Error;

    fn part(&mut self, part: &'static modules::Listed) -> Result<impl Source<Error = Error>, Error> {
        self.0.set(self.0.get() + 1);
        Ok(Stored::new(part.name))
    }

    fn area(&mut self, _: usize) -> Result<impl Source<Error = Error>, Error> {
        Err::<Stored, _>(Error::Gone)
    }

    fn write(&mut self, _: usize, _: usize, _: &[u8], _: Beside<'_>) -> Result<(), Error> {
        Err(Error::Gone)
    }

    fn forget(&mut self, _: usize) {}
}

/// What the shell gets of it.
pub struct Lent(pub &'static Store);

pub enum Code {
    Flash(&'static dyn Gate<Marked>),
    Card(rooms::Code),
}

impl Deref for Code {
    type Target = dyn Gate<Marked>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Flash(gate) => *gate,
            Self::Card(code) => &**code,
        }
    }
}

impl Memory for Lent {
    type Cases = Marked;
    type Place<T: Stays> = Room<T>;
    type Block<H: Stays + Default> = Erased<H>;
    type Away = BothBlocks<Self>;
    type Code = Code;
    type Work<R: Registry> = Work;
    type Found<R: Registry> = Found;
    type Held<R: Registry> = Erased<()>;
    type Path = PathOfDisk;

    const LIBRARY: Library = Library::Parts;

    fn keep_path(&mut self, path: &Line) -> PathOfDisk {
        self.0.shelves.1.keep(path)
    }

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        Rooms::<true>(&self.0.shelves).place()
    }

    fn first<T: Stays + Default>(&mut self) -> Room<T> {
        Rooms::<true>(&self.0.shelves).first()
    }

    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Erased<H>, NotHere> {
        Rooms::<true>(&self.0.shelves).block(shape)
    }

    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Erased<H> {
        Rooms::<true>(&self.0.shelves).first_block(shape)
    }

    fn work<R: Registry>(&mut self, part: PartId, wanted: Wanted<'_, Marked, PathOfDisk>) -> Option<Work> {
        Rooms::<true>(&self.0.shelves).work::<R>(part, wanted)
    }

    fn see<R: Registry>(found: &Found) -> oxiflipper_ui::Found<'_, Marked> {
        <Rooms>::see::<R>(found)
    }

    fn open<R: Registry>(found: Found, to: &mut dyn FnMut(parts::Lent<'_>)) {
        <Rooms>::open::<R>(found, to);
    }

    fn lend<R: Registry>(block: Erased<()>, area: u8) -> Result<Erased<()>, Erased<()>> {
        <Rooms>::lend::<R>(block, area)
    }

    fn take_back<R: Registry>(held: Erased<()>) -> Erased<()> {
        <Rooms>::take_back::<R>(held)
    }

    fn code(
        &mut self,
        area: &'static str,
        part: PartId,
        gate: Option<&'static dyn Gate<Marked>>,
    ) -> Result<Code, NotHere> {
        match gate {
            Some(gate) if !self.0.is_on_card.get() => Ok(Code::Flash(gate)),
            _ => Rooms::<true>(&self.0.shelves).code(area, part, None).map(Code::Card),
        }
    }

    fn always(gate: &'static dyn Gate<Marked>) -> Code {
        Code::Flash(gate)
    }

    fn put_away(&mut self, room: Erased<Front>, held: Erased<()>) -> Result<BothBlocks<Self>, BothBlocks<Self>> {
        Err((room, held))
    }

    fn bring_back(&mut self, away: BothBlocks<Self>) -> Result<BothBlocks<Self>, (BothBlocks<Self>, NotHere)> {
        Ok(away)
    }
}
