// SPDX-License-Identifier: GPL-3.0-only

//! The shelves of the device with files that are in the flash, and the same shell with all code there, to compare. What an
//! area knows stays in memory.

use core::{cell::Cell, ops::Deref};

use oxiflipper_firmware_modules::{Listed, Marked, Seen};
use oxiflipper_modules::{self as modules, Bytes, Files};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Area, BothBlocks, Front, Gate, Library, Memory, NotHere, PartId, Registry, Shape, Stays};

use crate::{
    Stored,
    arena::Arena,
    loader::Loaded,
    made,
    rooms::{self, Erased, Found, Room, Rooms, Shelves},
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
        let shelves = Shelves(modules::Store::new(arena, &made::MANIFEST));
        Self { arena, shelves, is_on_card: Cell::new(false), loads: Cell::new(0) }
    }

    pub async fn run(&self) {
        self.shelves.0.run(async || InFlash(&self.loads)).await
    }

    /// A part that is there, for a work that it does.
    pub fn code(&self, area: &str, number: u8) -> Option<Loaded> {
        let part = Listed::of(area, number).filter(|_| self.is_on_card.get())?;
        self.shelves.0.code_here(self.shelves.0.find(part.file)?)
    }

    pub fn is_here(&self, part: &Listed) -> bool {
        self.code(part.area, part.number).is_some()
    }
}

struct InFlash<'s>(&'s Cell<u32>);

impl Files for InFlash<'_> {
    type Error = Error;

    async fn part(&mut self, part: &'static modules::Listed) -> Result<impl Bytes<Error = Error>, Error> {
        self.0.set(self.0.get() + 1);
        Ok(Stored::new(Listed::by_file(part.name).ok_or(Error::NotFound)?))
    }

    async fn write(&mut self, _: usize, _: usize, _: &[u8]) -> Result<(), Error> {
        Err(Error::Gone)
    }

    async fn read(&mut self, _: usize, _: usize, _: &mut [u8]) -> Result<(), Error> {
        Err(Error::Gone)
    }

    async fn forget(&mut self, _: usize) {}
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
    type Found<R: Registry> = R::Found;
    type Parcel<R: Registry> = Found<R>;

    const LIBRARY: Library = Library::Parts;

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

    fn held<A: Area>(block: Erased<()>) -> Result<Room<A::Held>, Erased<()>> {
        <Rooms>::held::<A>(block)
    }

    fn block_of<A: Area>(held: Room<A::Held>) -> Erased<()> {
        <Rooms>::block_of::<A>(held)
    }

    fn see_found<R: Registry>(found: &R::Found) -> Seen<'_> {
        <Rooms>::see_found::<R>(found)
    }

    fn parcel<R: Registry>(found: R::Found) -> Found<R> {
        <Rooms>::parcel::<R>(found)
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
