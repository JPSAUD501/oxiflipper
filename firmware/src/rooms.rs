// SPDX-License-Identifier: GPL-3.0-only

//! Where the open areas are: each has a block of the arena, as large as it says. Their code is all in flash, and nothing
//! of them goes on the card yet.

use core::{convert::Infallible, mem::MaybeUninit};

use oxiflipper_ui::{Area, Door, Memory, NotHere, PartId, Stays};

use crate::arena::{Arena, Place};

pub struct Rooms(pub &'static Arena);

/// Most values are written in place, but some are on the stack for a moment. So each type has a frame of its own.
#[inline(never)]
fn fill<T: Default>(place: &mut MaybeUninit<T>) -> &mut T {
    place.write(T::default())
}

impl Memory for Rooms {
    type Place<T: Stays> = Place<'static, T>;
    type Away<T: Stays> = Infallible;
    type Code<A: Area> = &'static dyn Door<A>;

    fn place<T: Stays + Default>(&mut self) -> Result<Place<'static, T>, NotHere> {
        self.0.place(fill).ok_or(NotHere::NoRoom)
    }

    /// It is asked for as the device starts, and where not even that has room there is nothing to show.
    fn first<T: Stays + Default>(&mut self) -> Place<'static, T> {
        defmt::unwrap!(self.0.place(fill))
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<&'static dyn Door<A>, NotHere> {
        Ok(A::code(part.part))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Place<'static, T>,
        held: Place<'static, U>,
    ) -> Result<(Infallible, Infallible), (Place<'static, T>, Place<'static, U>)> {
        Err((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Infallible,
        _: Infallible,
    ) -> Result<(Place<'static, T>, Place<'static, U>), ((Infallible, Infallible), NotHere)> {
        match room {}
    }
}
