// SPDX-License-Identifier: GPL-3.0-only

//! A work on its way from the shell to whoever does it, and what that finds on its way back. Neither side needs to know
//! what is on a [`Slip`], so whoever passes it on is there once for all areas and keeps nothing as large as a work.

use core::{
    cell::Cell,
    marker::PhantomData,
    ptr::NonNull,
    task::{Context, Poll},
};

use oxiflipper_app::{Hears, Progress, Tell};
use oxiflipper_firmware_modules::{Lent, Marked, Seen};
use oxiflipper_ports::WakerSlot;
use oxiflipper_ui::{Area, Cases as _, Lasted, Lasting, PartId, Shape, sort};

use crate::{
    arena::Block,
    rooms::{Store, place, plan},
};

/// What there is to do. Its clones are the same one.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "what lasts goes on while the arena has no room for it")]
pub enum Work {
    /// It takes no memory, so it can begin while an app has all of it.
    Lasts(#[allow(dead_code, reason = "nobody does it yet, except in a trial")] Lasting),
    Of(Slip),
}

/// What was found.
pub enum Found {
    Lasts(Lasted),
    Of(Fact),
}

/// A work of an area, in a block of the arena with places for what it finds. The block is there for as long as anybody has
/// one of its clones or a [`Fact`] of it.
pub struct Slip {
    inside: NonNull<Inside>,
    _inside: PhantomData<Inside>,
}

/// It is at the start of its own block.
struct Inside {
    block: Block<'static>,
    shape: &'static Shape,
    part: PartId,
    /// How many have it.
    count: Cell<usize>,
    /// A bit for each fact that is there.
    facts: Cell<u8>,
    /// The job, when there is no place for another fact.
    room: WakerSlot,
}

/// One of the things that a work found. Its place is free again when this is dropped.
pub struct Fact {
    slip: Slip,
    at: usize,
}

impl Slip {
    /// There is none when it has no room.
    pub fn new(store: &Store, shape: &'static Shape, part: PartId, work: Seen<'_>) -> Option<Self> {
        let (layout, at_work, _) = plan::<Inside>(shape)?;
        let block = store.block_now(layout)?;
        defmt::assert!(block.fits(layout));
        let start = block.start();
        // SAFETY: the layout has room for the work there, and nobody else has the block.
        if !unsafe { work.copy_to(start.add(at_work), shape.first) } {
            return None;
        }
        let inside = Inside { block, shape, part, count: Cell::new(1), facts: Cell::new(0), room: WakerSlot::new() };
        // SAFETY: it is at the start of that layout, and owns the block from now on.
        unsafe { start.cast().write(inside) };
        Some(Self { inside: start.cast(), _inside: PhantomData })
    }

    fn inside(&self) -> &Inside {
        // SAFETY: it is there until the last one goes, and nobody has it to change.
        unsafe { self.inside.as_ref() }
    }

    fn work(&self) -> Seen<'_> {
        let shape = self.inside().shape;
        let at = plan::<Inside>(shape).map_or(0, |(_, at_work, _)| at_work);
        // SAFETY: `new` put a work with this label there, and nobody changes it.
        unsafe { Seen::new(self.inside.cast().add(at), Some(shape.first)) }
    }

    fn place(&self, at: usize) -> NonNull<u8> {
        let shape = self.inside().shape;
        let row = plan::<Inside>(shape).map_or(0, |(_, _, at_row)| at_row);
        // SAFETY: the row is in the block.
        place(unsafe { self.inside.cast().add(row) }, shape.each, at)
    }

    fn free(&self) -> Option<usize> {
        let Inside { shape, facts, .. } = self.inside();
        (0..shape.count.into()).find(|at| facts.get() & 1 << at == 0)
    }

    /// Puts it in a place that is [free](Self::free), unless it is of another area.
    fn keep<A: Area>(&self, at: usize, found: A::Found) -> Option<Fact> {
        let Inside { shape, facts, .. } = self.inside();
        let mut is_there = false;
        // SAFETY: the place has room for what the label says. It is free, so nobody has an address of it.
        unsafe { Lent::place(self.place(at), shape.each, &mut is_there) }.put::<A, sort::Found>(found);
        is_there.then(|| {
            facts.set(facts.get() | 1 << at);
            Fact { slip: self.clone(), at }
        })
    }
}

impl Clone for Slip {
    fn clone(&self) -> Self {
        let count = &self.inside().count;
        count.set(count.get() + 1);
        Self { inside: self.inside, _inside: PhantomData }
    }
}

impl Drop for Slip {
    fn drop(&mut self) {
        let count = self.inside().count.get() - 1;
        self.inside().count.set(count);
        if count == 0 {
            // SAFETY: nobody else has it any more, and nobody reads it again. What else is in the block `Stays`, so there is
            // nothing to drop.
            drop(unsafe { self.inside.read() }.block);
        }
    }
}

impl Fact {
    pub fn seen(&self) -> Seen<'_> {
        // SAFETY: `Slip::keep` put it there with this label, and only this has it.
        unsafe { Seen::new(self.slip.place(self.at), Some(self.slip.inside().shape.each)) }
    }

    /// Gives it to somebody who may take it out.
    pub fn open(self, to: &mut dyn FnMut(Lent<'_>)) {
        let mut is_there = true;
        // SAFETY: as in `seen`, and this is gone after it.
        to(unsafe { Lent::place(self.slip.place(self.at), self.slip.inside().shape.each, &mut is_there) });
    }
}

impl Drop for Fact {
    fn drop(&mut self) {
        let Inside { facts, room, .. } = self.slip.inside();
        facts.set(facts.get() & !(1 << self.at));
        room.wake();
    }
}

/// How a job of an area tells what it finds, on the way to the runner. It is for a [`Tell`].
pub struct Telling<'r, A> {
    work: &'r Work,
    tell: Tell<'r, Found>,
    _area: PhantomData<fn() -> A>,
}

#[allow(dead_code, reason = "nobody does the works of the areas yet, except in a trial")]
impl Work {
    /// The work itself, for whoever knows its area. There is none when it is of another one, or [lasts](Work::Lasts).
    pub fn look<A: Area>(&self) -> Option<&A::Work> {
        if let Self::Of(slip) = self { Marked::look::<A, sort::Work>(slip.work()) } else { None }
    }

    /// The same once more, for whoever keeps it longer. To clone one takes code for each field of each work of the area.
    pub fn copy<A: Area>(&self) -> Option<A::Work> {
        // SAFETY: it is there, and it `Stays`, so it is plain bytes: nothing drops it, and nothing goes wrong when they are
        // there twice.
        self.look::<A>().map(|work| unsafe { NonNull::from(work).read() })
    }

    /// The part that wants it, and whose code does it. What lasts needs none.
    pub fn part(&self) -> Option<PartId> {
        if let Self::Of(slip) = self { Some(slip.inside().part) } else { None }
    }

    /// Something that it found, as the shell hears of it. There is none when it is of another area, or when all places for
    /// that are taken.
    pub fn found<A: Area>(&self, found: A::Found) -> Option<Found> {
        match self {
            Self::Lasts(_) => A::lasted_of(&found).map(Found::Lasts),
            Self::Of(slip) => slip.keep::<A>(slip.free()?, found).map(Found::Of),
        }
    }

    pub fn telling<'r, A: Area>(&'r self, tell: Tell<'r, Found>) -> Telling<'r, A> {
        Telling { work: self, tell, _area: PhantomData }
    }
}

impl<A: Area> Hears<A::Found> for Telling<'_, A> {
    fn poll_fact(&self, cx: &mut Context<'_>, fact: &mut Option<A::Found>) -> Poll<()> {
        if let Work::Of(slip) = self.work
            && slip.free().is_none()
        {
            slip.inside().room.register(cx.waker());
            return Poll::Pending;
        }
        let mut found = match self.work {
            // One that says something else of itself says it to nobody.
            Work::Lasts(_) => fact.as_ref().and_then(A::lasted_of).map(Found::Lasts),
            Work::Of(_) => fact.take().and_then(|fact| self.work.found::<A>(fact)),
        };
        if found.is_none() {
            return Poll::Ready(());
        }
        let told = self.tell.poll_fact(cx, &mut found);
        // The runner may still have those of the value before.
        if let Some(Found::Of(back)) = found {
            back.open(&mut |back| *fact = Marked::take::<A, sort::Found>(back));
        }
        told
    }

    fn progress(&self, Progress { done, total }: Progress) {
        self.tell.progress(done, total);
    }
}
