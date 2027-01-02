// SPDX-License-Identifier: GPL-3.0-only

//! A work on its way from the shell to whoever does it, and what that finds on its way back. Neither side needs to know
//! what is on a [`Slip`], so whoever passes it on is there once for all areas and keeps nothing as large as a work.

use core::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    ptr::NonNull,
    task::{Context, Poll, ready},
};

use oxiflipper_app::{Hears, Progress, Tell};
use oxiflipper_design::Line as Path;
use oxiflipper_firmware_modules::{Lent, Line, Marked, Seen};
use oxiflipper_ports::{WakerSlot, disk::User};
use oxiflipper_ui::{Area, Cases as _, Lasted, Lasting, PartId, Shape, sort};

use crate::{
    arena::Block,
    rooms::{Store, place, plan},
};

/// What there is to do. Its clones are the same one.
#[derive(Clone)]
pub enum Work {
    /// It takes no memory, so it can begin while an app has all of it.
    Lasts(#[allow(dead_code, reason = "nobody does it yet, except in a trial")] Lasting<PathOfDisk>),
    Of(Slip),
}

/// The path of the disk that the person lends, and who has the cable meanwhile. One is lent at a time, so both are here
/// once for all that pass its work on, and what that finds.
pub struct LentDisk(RefCell<Words>);

struct Words {
    /// Each path that took the place of another one has the next number.
    number: u32,
    path: Path,
    user: User,
}

/// That path, for as long as the same disk is lent.
#[derive(Clone, Copy)]
pub struct PathOfDisk {
    at: &'static LentDisk,
    number: u32,
}

/// Whoever had the cable last, by the time that somebody looks.
#[derive(Clone, Copy)]
pub struct UserOfCable(&'static LentDisk);

impl LentDisk {
    pub const fn new() -> Self {
        Self(RefCell::new(Words { number: 0, path: Path::EMPTY, user: User::EMPTY }))
    }

    pub fn keep(&'static self, path: &Path) -> PathOfDisk {
        let words = &mut *self.0.borrow_mut();
        if words.path != *path {
            words.number = words.number.wrapping_add(1);
            words.path.clone_from(path);
        }
        PathOfDisk { at: self, number: words.number }
    }
}

#[allow(dead_code, reason = "nobody lends a disk yet, except in a trial")]
impl PathOfDisk {
    /// None when another disk is lent by now.
    pub fn read(self) -> Option<Path> {
        let words = self.at.0.borrow();
        (words.number == self.number).then(|| words.path.clone())
    }

    fn keep_user(self, user: &User) -> UserOfCable {
        self.at.0.borrow_mut().user.clone_from(user);
        UserOfCable(self.at)
    }
}

impl UserOfCable {
    pub fn read(self) -> User {
        self.0.0.borrow().user.clone()
    }
}

/// What a work that [lasts](Work::Lasts) found. There is a cable in it only for the one that lends a disk.
fn lasted_of<A: Area>(work: &Lasting<PathOfDisk>, found: &A::Found) -> Option<Found> {
    Some(Found::Lasts(match (A::lasted_of(found)?, work) {
        (Lasted::Supply(supply), _) => Lasted::Supply(supply),
        (Lasted::Disk(state), _) => Lasted::Disk(state),
        (Lasted::Cable(user), Lasting::Disk { path, .. }) => Lasted::Cable(path.keep_user(&user)),
        (Lasted::Cable(_), Lasting::FiveVolts | Lasting::Beacon { .. }) => return None,
    }))
}

/// What was found.
pub enum Found {
    Lasts(Lasted<UserOfCable>),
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

    /// Copies what was found to a place that is [free](Self::free). There is none when that is of another area.
    fn keep(&self, at: usize, found: Seen<'_>) -> Option<Fact> {
        let Inside { shape, facts, .. } = self.inside();
        let mut is_there = false;
        // SAFETY: the place has room for what the label says. It is free, so nobody has an address of it.
        unsafe { Lent::place(self.place(at), shape.each, &mut is_there) }.copy(found);
        is_there.then(|| {
            facts.set(facts.get() | 1 << at);
            Fact { slip: self.clone(), at }
        })
    }

    /// The same as soon as there is such a place, and the runner has room for it too. That may still have all of those of
    /// the value before.
    fn poll_keep(&self, tell: &Tell<'_, Found>, cx: &mut Context<'_>, found: Option<Seen<'_>>) -> Poll<()> {
        let Some(at) = self.free() else {
            self.inside().room.register(cx.waker());
            return Poll::Pending;
        };
        ready!(tell.poll_fact(cx, &mut None));
        tell.poll_fact(cx, &mut found.and_then(|found| self.keep(at, found)).map(Found::Of))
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

/// The same for a part, whichever area it is of.
#[allow(dead_code, reason = "nobody does the works of the areas yet, except in a trial")]
pub struct OnLine<'r> {
    pub work: &'r Work,
    pub tell: Tell<'r, Found>,
    /// The latest value of the work, once.
    pub change: &'r dyn Fn() -> Option<Work>,
}

#[allow(dead_code, reason = "nobody does the works of the areas yet, except in a trial")]
impl Work {
    /// The work itself, for whoever knows its area. There is none when it is of another one, or [lasts](Work::Lasts).
    pub fn look<A: Area>(&self) -> Option<&A::Work> {
        if let Self::Of(slip) = self { Marked::look::<A, sort::Work>(slip.work()) } else { None }
    }

    /// The same as a value of its own, which nothing has to be copied for piece by piece.
    pub fn copy<A: Area>(&self) -> Option<A::Work> {
        self.seen()?.copy::<A, sort::Work>()
    }

    /// For whoever gives it to a part. What [lasts](Work::Lasts) is not done by one.
    pub fn seen(&self) -> Option<Seen<'_>> {
        if let Self::Of(slip) = self { Some(slip.work()) } else { None }
    }

    /// The part that wants it, and whose code does it. What lasts needs none.
    pub fn part(&self) -> Option<PartId> {
        if let Self::Of(slip) = self { Some(slip.inside().part) } else { None }
    }

    /// Something that it found, as the shell hears of it. There is none when it is of another area, or when all places for
    /// that are taken.
    pub fn found<A: Area>(&self, found: A::Found) -> Option<Found> {
        match self {
            Self::Lasts(work) => lasted_of::<A>(work, &found),
            Self::Of(slip) => slip.keep(slip.free()?, Marked::see::<A, sort::Found>(&found)).map(Found::Of),
        }
    }

    pub fn telling<'r, A: Area>(&'r self, tell: Tell<'r, Found>) -> Telling<'r, A> {
        Telling { work: self, tell, _area: PhantomData }
    }
}

impl<A: Area> Hears<A::Found> for Telling<'_, A> {
    fn poll_fact(&self, cx: &mut Context<'_>, fact: &mut Option<A::Found>) -> Poll<()> {
        match self.work {
            Work::Of(slip) => {
                ready!(slip.poll_keep(&self.tell, cx, fact.as_ref().map(Marked::see::<A, sort::Found>)));
                *fact = None;
                Poll::Ready(())
            }
            Work::Lasts(work) => {
                ready!(self.tell.poll_fact(cx, &mut None));
                // One that says something else of itself says it to nobody.
                let mut lasted = fact.take().and_then(|fact| lasted_of::<A>(work, &fact));
                self.tell.poll_fact(cx, &mut lasted)
            }
        }
    }

    fn progress(&self, Progress { done, total }: Progress) {
        self.tell.progress(done, total);
    }
}

impl Line for OnLine<'_> {
    fn change(&self, to: Lent<'_>) {
        if let Some(work) = (self.change)()
            && let Some(seen) = work.seen()
        {
            to.copy(seen);
        }
    }

    fn poll_found(&self, cx: &mut Context<'_>, found: Option<Seen<'_>>) -> Poll<()> {
        match self.work {
            Work::Of(slip) => slip.poll_keep(&self.tell, cx, found),
            // No part does it.
            Work::Lasts(_) => Poll::Ready(()),
        }
    }

    fn progress(&self, Progress { done, total }: Progress) {
        self.tell.progress(done, total);
    }
}
