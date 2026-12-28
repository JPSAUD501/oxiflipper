// SPDX-License-Identifier: GPL-3.0-only

//! The memory of the firmware for a trial that has all of its few areas in its own flash, and no part on the card.

use oxiflipper_modules::{Build, Manifest};
use oxiflipper_ui::{Area, Door, Memory, NotHere, Own, PartId, Stays};

use crate::{
    arena::Arena,
    rooms::{Away, Room, Rooms, Shelves},
};

static NO_PARTS: Manifest = Manifest { build: Build([0; 16]), lent: &[], modules: &[] };

pub struct InFlash(Rooms);

impl InFlash {
    /// Only once.
    pub fn new(arena: &'static Arena) -> Self {
        Self(Rooms(Shelves::start(arena, &NO_PARTS)))
    }
}

impl Memory for InFlash {
    type Place<T: Stays> = Room<T>;
    type Away<T: Stays> = Away<T>;
    type Code<A: Area> = &'static dyn Door<A>;
    type Extra<T: Stays + Default> = Own<T>;

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        self.0.place()
    }

    fn first<T: Stays + Default>(&mut self) -> Room<T> {
        self.0.first()
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<&'static dyn Door<A>, NotHere> {
        Ok(A::whole_code().unwrap_or_else(|| A::code(part.part)))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Room<T>,
        held: Room<U>,
    ) -> Result<(Away<T>, Away<U>), (Room<T>, Room<U>)> {
        self.0.put_away(room, held)
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Away<T>,
        held: Away<U>,
    ) -> Result<(Room<T>, Room<U>), ((Away<T>, Away<U>), NotHere)> {
        self.0.bring_back(room, held)
    }
}
