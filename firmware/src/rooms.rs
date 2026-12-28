// SPDX-License-Identifier: GPL-3.0-only

//! Where the open areas are: each has a block of the arena, as large as it says. Their code is all in flash, and nothing
//! of them goes on the card yet.

use core::{
    alloc::Layout,
    convert::Infallible,
    marker::PhantomData,
    mem::{MaybeUninit, needs_drop},
    ops::{Deref, DerefMut},
};

use oxiflipper_ui::{Area, Door, Memory, NotHere, Own, PartId, Stays};

use crate::arena::{Arena, Block};

pub struct Rooms(pub &'static Arena);

/// A value in a block of the arena, which is free again when this is dropped.
pub struct Room<T> {
    block: Block<'static>,
    _value: PhantomData<T>,
}

impl<T> Deref for Room<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: `Rooms::place` put the value there, in a block that has the size and the alignment of `T`. The block is
        // nobody else's, and stays where it is for as long as `self`.
        unsafe { self.block.start().cast().as_ref() }
    }
}

impl<T> DerefMut for Room<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as in `deref`, and `self` is borrowed for as long as the value.
        unsafe { self.block.start().cast().as_mut() }
    }
}

/// Most values are written in place, but some are on the stack for a moment. So each type has a frame of its own.
#[inline(never)]
fn fill<T: Default>(place: &mut MaybeUninit<T>) {
    place.write(T::default());
}

impl Memory for Rooms {
    type Place<T: Stays> = Room<T>;
    type Away<T: Stays> = Infallible;
    type Code<A: Area> = &'static dyn Door<A>;
    type Extra<T: Stays + Default> = Own<T>;

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        const { assert!(!needs_drop::<T>(), "nothing would drop it") }
        let block = self.0.block(Layout::new::<T>()).ok_or(NotHere::NoRoom)?;
        // SAFETY: the block has the size and the alignment of `T`, and nobody else has an address of it.
        fill(unsafe { block.start().cast::<MaybeUninit<T>>().as_mut() });
        Ok(Room { block, _value: PhantomData })
    }

    /// It is asked for as the device starts, and where not even that has room there is nothing to show.
    fn first<T: Stays + Default>(&mut self) -> Room<T> {
        defmt::unwrap!(self.place().ok())
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<&'static dyn Door<A>, NotHere> {
        Ok(A::whole_code().unwrap_or_else(|| A::code(part.part)))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Room<T>,
        held: Room<U>,
    ) -> Result<(Infallible, Infallible), (Room<T>, Room<U>)> {
        Err((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Infallible,
        _: Infallible,
    ) -> Result<(Room<T>, Room<U>), ((Infallible, Infallible), NotHere)> {
        match room {}
    }
}
