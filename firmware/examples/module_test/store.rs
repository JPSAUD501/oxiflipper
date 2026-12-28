// SPDX-License-Identifier: GPL-3.0-only

//! The shelves of the device with files that are in the flash, and the same shell with all code there, to compare. What an
//! area knows stays in memory.

use core::{cell::Cell, ops::Deref};

use oxiflipper_firmware_modules::Listed;
use oxiflipper_modules::{self as modules, Bytes, Files};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Area, Door, Memory, NotHere, Own, PartId, Stays};

use crate::{
    Stored,
    arena::Arena,
    loader::Loaded,
    made,
    rooms::{self, Room, Rooms, Shelves},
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

pub enum Code<A: Area> {
    Flash(&'static dyn Door<A>),
    Card(rooms::Code<A>),
}

impl<A: Area> Deref for Code<A> {
    type Target = dyn Door<A>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Flash(door) => *door,
            Self::Card(code) => &**code,
        }
    }
}

impl Memory for Lent {
    type Place<T: Stays> = Room<T>;
    type Away<T: Stays> = Room<T>;
    type Code<A: Area> = Code<A>;
    type Extra<T: Stays + Default> = Own<T>;

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        Rooms(&self.0.shelves).place()
    }

    fn first<T: Stays + Default>(&mut self) -> Room<T> {
        Rooms(&self.0.shelves).first()
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<Code<A>, NotHere> {
        if self.0.is_on_card.get() {
            return Rooms(&self.0.shelves).code(part).map(Code::Card);
        }
        Ok(Code::Flash(A::code(part.part)))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Room<T>,
        held: Room<U>,
    ) -> Result<(Room<T>, Room<U>), (Room<T>, Room<U>)> {
        Err((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Room<T>,
        held: Room<U>,
    ) -> Result<(Room<T>, Room<U>), ((Room<T>, Room<U>), NotHere)> {
        Ok((room, held))
    }
}
