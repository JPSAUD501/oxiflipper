// SPDX-License-Identifier: GPL-3.0-only

//! Where the open areas are: each has a block of the arena, as large as it says. Their code is all in flash, and nothing
//! of them goes on the card yet.

use core::{
    alloc::Layout,
    convert::Infallible,
    marker::PhantomData,
    mem::{MaybeUninit, needs_drop},
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

use oxiflipper_firmware_modules::{Lent, Marked, Seen};
use oxiflipper_ui::{
    Area, Block as _, BothBlocks, Cases as _, Front, Gate, Label, Memory, NotHere, Opened, Parcel, PartId, Registry,
    Row, Shape, Stays, oxi::ProblemCode, sort,
};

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

/// Memory of a [`Shape`] with an `H` in front of it, in a block of the arena.
pub struct Erased<H> {
    block: Block<'static>,
    shape: &'static Shape,
    is_filled: bool,
    /// A bit for each value of the row that is there.
    row: u8,
    _front: PhantomData<H>,
}

/// Where the values are behind the `H`, and how much all of it takes. There is none for a shape that is larger than any
/// memory.
fn plan<H>(shape: &Shape) -> Option<(Layout, usize, usize)> {
    let (first, each) = (shape.first.layout()?, shape.each.layout()?);
    // The size of a type is a multiple of its alignment, so there is nothing between two of them.
    let row = Layout::from_size_align(each.size().checked_mul(shape.count.into())?, each.align()).ok()?;
    let (layout, at_first) = Layout::new::<H>().extend(first).ok()?;
    let (layout, at_row) = layout.extend(row).ok()?;
    Some((layout, at_first, at_row))
}

impl<H> Erased<H> {
    fn places(&self) -> (NonNull<u8>, NonNull<u8>) {
        let (_, first, row) = plan::<H>(self.shape).unwrap_or((Layout::new::<()>(), 0, 0));
        let start = self.block.start();
        (start.map_addr(|start| start.saturating_add(first)), start.map_addr(|start| start.saturating_add(row)))
    }
}

/// The values behind the first one.
pub struct Values<'a> {
    start: NonNull<u8>,
    each: Label,
    count: u8,
    is_there: &'a mut u8,
}

fn place(start: NonNull<u8>, each: Label, at: usize) -> NonNull<u8> {
    let size = each.layout().map_or(0, |each| each.size());
    start.map_addr(|start| start.saturating_add(at * size))
}

impl Row<Marked> for Values<'_> {
    fn one(&self, at: usize) -> Option<Seen<'_>> {
        let is_there = at < self.count.into() && *self.is_there & 1 << at != 0;
        // SAFETY: the bit is only there with the value, and nobody changes it while `self` is borrowed.
        is_there.then(|| unsafe { Seen::new(place(self.start, self.each, at), Some(self.each)) })
    }

    fn keep(&mut self, at: usize, value: Lent<'_>) {
        if at < self.count.into() {
            // SAFETY: the shape has room for this one there, and only this has the row.
            let is_one = unsafe { Marked::peek(&value).copy_to(place(self.start, self.each, at), self.each) };
            *self.is_there = *self.is_there & !(1 << at) | u8::from(is_one) << at;
        }
    }

    fn copy(&mut self, from: usize, to: usize) {
        if from == to || to >= self.count.into() {
            return;
        }
        // SAFETY: as in `keep`, and the two are apart.
        let is_one =
            self.one(from).is_some_and(|one| unsafe { one.copy_to(place(self.start, self.each, to), self.each) });
        *self.is_there = *self.is_there & !(1 << to) | u8::from(is_one) << to;
    }

    fn empty(&mut self, at: usize) {
        *self.is_there &= !(1 << at);
    }
}

impl<H: 'static> oxiflipper_ui::Block<H, Marked> for Erased<H> {
    type Row<'a> = Values<'a>;

    fn front(&self) -> &H {
        // SAFETY: `Rooms::block` put it at the start, and `self` is borrowed for as long as this is there.
        unsafe { self.block.start().cast().as_ref() }
    }

    fn first(&self) -> Seen<'_> {
        // SAFETY: the code of the area said that it filled the place, and `self` is borrowed for as long as this is there.
        unsafe { Seen::new(self.places().0, self.is_filled.then_some(self.shape.first)) }
    }

    fn one(&self, at: usize) -> Option<Seen<'_>> {
        let Shape { each, count, .. } = *self.shape;
        let is_there = at < count.into() && self.row & 1 << at != 0;
        // SAFETY: the bit is only there with the value, and `self` is borrowed for as long as this is there.
        is_there.then(|| unsafe { Seen::new(place(self.places().1, each, at), Some(each)) })
    }

    fn open(&mut self) -> Opened<'_, H, Marked, Values<'_>> {
        let (first, start) = self.places();
        let Shape { first: label, each, count } = *self.shape;
        Opened {
            // SAFETY: `Rooms::block` put it at the start. The three are apart, and `self` is borrowed for as long as they are
            // there.
            front: unsafe { self.block.start().cast().as_mut() },
            // SAFETY: the block has room for what the label says there.
            first: unsafe { Lent::place(first, label, &mut self.is_filled) },
            row: Values { start, each, count, is_there: &mut self.row },
        }
    }
}

/// What a work found, with the value still where the registry has it.
pub struct Found<R: Registry>(R::Found);

impl<R: Registry> Parcel<Marked> for Found<R> {
    fn seen(&self) -> Seen<'_> {
        R::see_found::<Marked>(&self.0)
    }

    fn lent(&mut self) -> Lent<'_> {
        R::lend_found::<Marked>(&mut self.0)
    }
}

impl Memory for Rooms {
    type Cases = Marked;
    type Place<T: Stays> = Room<T>;
    type Block<H: Stays + Default> = Erased<H>;
    type Away = Infallible;
    type Code = &'static dyn Gate<Marked>;
    type Found<R: Registry> = R::Found;
    type Parcel<R: Registry> = Found<R>;

    const IN_PROGRAM: Option<&'static [&'static str]> = None;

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

    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Erased<H>, NotHere> {
        const { assert!(!needs_drop::<H>(), "nothing would drop it") }
        let (layout, ..) = plan::<H>(shape).ok_or(NotHere::NoRoom)?;
        let block = self.0.block(layout).ok_or(NotHere::NoRoom)?;
        // SAFETY: the `H` is at the start of that layout, and nobody else has an address of it.
        fill(unsafe { block.start().cast::<MaybeUninit<H>>().as_mut() });
        Ok(Erased { block, shape, is_filled: false, row: 0, _front: PhantomData })
    }

    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Erased<H> {
        defmt::unwrap!(self.block(shape).ok())
    }

    fn held<A: Area>(block: Erased<()>) -> Result<Room<A::Held>, Erased<()>> {
        // With nothing in front of it, the value is at the start of its block.
        match Marked::look::<A, sort::Held>(block.first()) {
            Some(_) => Ok(Room { block: block.block, _value: PhantomData }),
            None => Err(block),
        }
    }

    fn block_of<A: Area>(held: Room<A::Held>) -> Erased<()> {
        let shape = const { &Shape::held::<A>() };
        Erased { block: held.block, shape, is_filled: true, row: 0, _front: PhantomData }
    }

    fn see_found<R: Registry>(found: &R::Found) -> Seen<'_> {
        R::see_found::<Marked>(found)
    }

    fn parcel<R: Registry>(found: R::Found) -> Found<R> {
        Found(found)
    }

    fn code(&mut self, _: PartId, gate: Option<&'static dyn Gate<Marked>>) -> Result<Self::Code, NotHere> {
        gate.ok_or(NotHere::Not(ProblemCode::NotFound))
    }

    fn always(gate: &'static dyn Gate<Marked>) -> Self::Code {
        gate
    }

    fn put_away(&mut self, room: Erased<Front>, held: Erased<()>) -> Result<Infallible, BothBlocks<Self>> {
        Err((room, held))
    }

    fn bring_back(&mut self, away: Infallible) -> Result<BothBlocks<Self>, (Infallible, NotHere)> {
        match away {}
    }
}
