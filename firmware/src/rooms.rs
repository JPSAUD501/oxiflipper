// SPDX-License-Identifier: GPL-3.0-only

//! Where the open areas and their code are: in the arena, for as long as there is room, and else on the card.
//! `oxiflipper_modules` says what stays and what goes, and here the shell gets what it has no type for.

use core::{
    alloc::Layout,
    future::poll_fn,
    marker::PhantomData,
    mem::{MaybeUninit, needs_drop},
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

use oxiflipper_firmware_modules::{AREAS, Errand, Lent, Listed, Marked, Seen, Works};
use oxiflipper_modules::{self as modules, Lack, Manifest, Refusal, Trouble};
use oxiflipper_storage::Error;
use oxiflipper_ui::{
    Area, Block as _, BothBlocks, Cases as _, Front, Gate, Label, Library, Memory, NotHere, Opened, PartId, Registry,
    Row, Shape, Stays, Wanted, card_code, oxi::ProblemCode, sort,
};

use crate::{
    arena::{Arena, Block},
    loader::{Doing, Loaded, why_not},
    slips::{Found, Slip, Work},
};

pub type Store = modules::Store<&'static Arena, Error>;

/// Whoever has the card runs its [`Store::run`], and whoever has the shell gives it a [`Rooms`] and all of its news.
pub struct Shelves(pub Store);

/// The memory of the shell. A trial with all code in its own flash says that nothing `IS_ON_CARD`.
pub struct Rooms<const IS_ON_CARD: bool = true>(pub &'static Shelves);

/// A value in a block of the arena, which is free again when this is dropped.
pub struct Room<T> {
    block: Block<'static>,
    _value: PhantomData<T>,
}

/// Memory of a [`Shape`] with an `H` in front of it, in a block of the arena.
pub struct Erased<H> {
    block: Block<'static>,
    inside: Inside,
    _front: PhantomData<H>,
}

/// What is in such a block.
#[derive(Clone, Copy)]
struct Inside {
    shape: &'static Shape,
    is_filled: bool,
    /// A bit for each value of the row that is there.
    row: u8,
}

/// The two blocks that an area left when it made room, with what is in each.
pub struct Away {
    store: &'static Store,
    /// It is there until they are back.
    number: Option<modules::Away>,
    inside: [Inside; 2],
}

/// The screens of a part, wherever that is.
pub enum Code {
    Flash(&'static dyn Gate<Marked>),
    Card(Loaded),
}

impl Shelves {
    /// There is one of them. Apart from who asks, which would keep the room for it on the stack.
    #[inline(never)]
    pub fn start(arena: &'static Arena, manifest: &'static Manifest) -> &'static Self {
        defmt::unwrap!(cortex_m::singleton!(: Shelves = Shelves(Store::new(arena, manifest))))
    }

    /// For the shell: something came, or does not come, and why.
    pub async fn news(&self) -> Result<(), ProblemCode> {
        poll_fn(|context| self.0.poll_news(context)).await.map_err(code)
    }

    /// Begins a work of a part whose screens are open, with the ports of its area. It gives nothing when there is no memory
    /// for what it has while it goes on.
    #[allow(dead_code, reason = "nobody does the works of the areas yet")]
    pub fn begin<'j, A: Works>(&self, part: u8, errand: Errand<'j>, ports: A::Ports<'j>) -> Option<Doing<'j>> {
        let part = self.0.find(Listed::file_of(A::CARD.name, part)?)?;
        let code = self.0.code_here(part)?;
        let place = self.0.block_now(code.room()?)?;
        code.begin::<A>(place, errand, ports)
    }

    /// The same for a part that has its joint with it. It is once there for all areas.
    ///
    /// # Safety
    /// The ports are those of the joints of the area with this name, and are the part's from here on.
    #[allow(dead_code, reason = "only the whole firmware has such parts")]
    pub unsafe fn begin_joint<'j>(
        &self,
        area: &'static str,
        part: u8,
        errand: Errand<'j>,
        ports: NonNull<()>,
    ) -> Option<Doing<'j>> {
        let part = self.0.find(Listed::file_of(area, part)?)?;
        let code = self.0.code_here(part)?;
        let place = self.0.block_now(code.room()?)?;
        // SAFETY: as the caller promises.
        unsafe { code.begin_in(area, place, errand, ports) }
    }
}

/// What is said of it to a person or to a program.
fn code(trouble: Trouble<Error>) -> ProblemCode {
    match trouble {
        Trouble::Code(refusal) => why_not(refusal),
        // It is no part that is missing or damaged, so nothing can be put back.
        Trouble::Room(Refusal::Unread(error)) => match card_code(error) {
            ProblemCode::NotFound | ProblemCode::Changed | ProblemCode::Exists => ProblemCode::Failed,
            code => code,
        },
        Trouble::Room(_) => ProblemCode::Failed,
    }
}

impl From<Lack> for Missing {
    fn from(lack: Lack) -> Self {
        Self(match lack {
            Lack::Waits => NotHere::Waits,
            Lack::NoRoom => NotHere::NoRoom,
        })
    }
}

/// Between the two crates that have a word for the same.
struct Missing(NotHere);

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

/// Where the values are behind the `H`, and how much all of it takes. There is none for a shape that is larger than any
/// memory.
pub fn plan<H>(shape: &Shape) -> Option<(Layout, usize, usize)> {
    let (first, each) = (shape.first.layout()?, shape.each.layout()?);
    // The size of a type is a multiple of its alignment, so there is nothing between two of them.
    let row = Layout::from_size_align(each.size().checked_mul(shape.count.into())?, each.align()).ok()?;
    let (layout, at_first) = Layout::new::<H>().extend(first).ok()?;
    let (layout, at_row) = layout.extend(row).ok()?;
    Some((layout, at_first, at_row))
}

impl<H> Erased<H> {
    fn places(&self) -> (NonNull<u8>, NonNull<u8>) {
        let (_, first, row) = plan::<H>(self.inside.shape).unwrap_or((Layout::new::<()>(), 0, 0));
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

/// Where the value with this number is in a row that starts there.
pub fn place(start: NonNull<u8>, each: Label, at: usize) -> NonNull<u8> {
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
        unsafe { Seen::new(self.places().0, self.inside.is_filled.then_some(self.inside.shape.first)) }
    }

    fn one(&self, at: usize) -> Option<Seen<'_>> {
        let Shape { each, count, .. } = *self.inside.shape;
        let is_there = at < count.into() && self.inside.row & 1 << at != 0;
        // SAFETY: the bit is only there with the value, and `self` is borrowed for as long as this is there.
        is_there.then(|| unsafe { Seen::new(place(self.places().1, each, at), Some(each)) })
    }

    fn open(&mut self) -> Opened<'_, H, Marked, Values<'_>> {
        let (first, start) = self.places();
        let Shape { first: label, each, count } = *self.inside.shape;
        Opened {
            // SAFETY: `Rooms::block` put it at the start. The three are apart, and `self` is borrowed for as long as they are
            // there.
            front: unsafe { self.block.start().cast().as_mut() },
            // SAFETY: the block has room for what the label says there.
            first: unsafe { Lent::place(first, label, &mut self.inside.is_filled) },
            row: Values { start, each, count, is_there: &mut self.inside.row },
        }
    }
}

/// What the works of an area keep.
#[allow(dead_code, reason = "nobody does the works of the areas yet, except in a trial")]
impl Erased<()> {
    /// None when it is of another area.
    pub fn held<A: Area>(&mut self) -> Option<&mut A::Held> {
        Marked::open::<A, sort::Held>(self.open().first)
    }

    /// The same for good, and the way back.
    pub fn into_room<A: Area>(self) -> Result<Room<A::Held>, Self> {
        // With nothing in front of it, the value is at the start of its block.
        match Marked::look::<A, sort::Held>(self.first()) {
            Some(_) => Ok(Room { block: self.block, _value: PhantomData }),
            None => Err(self),
        }
    }

    pub fn from_room<A: Area>(held: Room<A::Held>) -> Self {
        let shape = const { &Shape::held::<A>() };
        Self { block: held.block, inside: Inside { shape, is_filled: true, row: 0 }, _front: PhantomData }
    }
}

impl Deref for Code {
    type Target = dyn Gate<Marked>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Flash(gate) => *gate,
            Self::Card(loaded) => &**loaded,
        }
    }
}

impl Drop for Away {
    fn drop(&mut self) {
        if let Some(away) = self.number.take() {
            self.store.forget(away);
        }
    }
}

impl<const IS_ON_CARD: bool> Memory for Rooms<IS_ON_CARD> {
    type Cases = Marked;
    type Place<T: Stays> = Room<T>;
    type Block<H: Stays + Default> = Erased<H>;
    type Away = Away;
    type Code = Code;
    type Work<R: Registry> = Work;
    type Found<R: Registry> = Found;
    type Held<R: Registry> = Erased<()>;

    const LIBRARY: Library = Library::Whole { except: if IS_ON_CARD { AREAS } else { &[] } };

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        const { assert!(!needs_drop::<T>(), "nothing would drop it") }
        let block = self.0.0.block(Layout::new::<T>()).map_err(|lack| Missing::from(lack).0)?;
        defmt::assert!(block.fits(Layout::new::<T>()));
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
        let block = self.0.0.block(layout).map_err(|lack| Missing::from(lack).0)?;
        defmt::assert!(block.fits(layout));
        // SAFETY: the `H` is at the start of that layout, and nobody else has an address of it.
        fill(unsafe { block.start().cast::<MaybeUninit<H>>().as_mut() });
        Ok(Erased { block, inside: Inside { shape, is_filled: false, row: 0 }, _front: PhantomData })
    }

    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Erased<H> {
        defmt::unwrap!(self.block(shape).ok())
    }

    fn work<R: Registry>(&mut self, part: PartId, wanted: Wanted<'_, Marked>) -> Option<Work> {
        Some(match wanted {
            Wanted::Lasts(what) => Work::Lasts(what.clone()),
            Wanted::Work(work) => {
                Work::Of(Slip::new(&self.0.0, &R::SHAPES.get(usize::from(part.area))?.job, part, work)?)
            }
        })
    }

    fn see<R: Registry>(found: &Found) -> oxiflipper_ui::Found<'_, Marked> {
        match found {
            Found::Lasts(lasted) => oxiflipper_ui::Found::Lasts(lasted),
            Found::Of(fact) => oxiflipper_ui::Found::Of(fact.seen()),
        }
    }

    fn open<R: Registry>(found: Found, to: &mut dyn FnMut(Lent<'_>)) {
        if let Found::Of(fact) = found {
            fact.open(to);
        }
    }

    fn lend<R: Registry>(block: Erased<()>, _: u8) -> Result<Erased<()>, Erased<()>> {
        Ok(block)
    }

    fn take_back<R: Registry>(held: Erased<()>) -> Erased<()> {
        held
    }

    fn code(
        &mut self,
        area: &'static str,
        part: PartId,
        gate: Option<&'static dyn Gate<Marked>>,
    ) -> Result<Code, NotHere> {
        if let Some(gate) = gate {
            return Ok(Code::Flash(gate));
        }
        let listed = Listed::file_of(area, part.part).and_then(|file| self.0.0.find(file));
        let listed = listed.ok_or(NotHere::Not(ProblemCode::NotFound))?;
        self.0.0.code(listed).map(Code::Card).map_err(|lack| Missing::from(lack).0)
    }

    fn always(gate: &'static dyn Gate<Marked>) -> Code {
        Code::Flash(gate)
    }

    fn put_away(&mut self, room: Erased<Front>, held: Erased<()>) -> Result<Away, BothBlocks<Self>> {
        let inside = [room.inside, held.inside];
        match self.0.0.put_away([room.block, held.block]) {
            Ok(away) => Ok(Away { store: &self.0.0, number: Some(away), inside }),
            Err(blocks) => Err(both(blocks, inside)),
        }
    }

    fn bring_back(&mut self, mut away: Away) -> Result<BothBlocks<Self>, (Away, NotHere)> {
        let [room, held] = away.inside;
        let layouts = plan::<Front>(room.shape).zip(plan::<()>(held.shape)).map(|(room, held)| [room.0, held.0]);
        let Some(layouts) = layouts else { return Err((away, NotHere::Not(ProblemCode::Failed))) };
        let Some(number) = away.number.take() else { return Err((away, NotHere::Not(ProblemCode::Failed))) };
        match away.store.bring_back(number, layouts) {
            Ok(blocks) => Ok(both(blocks, away.inside)),
            Err((number, lack)) => {
                away.number = Some(number);
                Err((away, Missing::from(lack).0))
            }
        }
    }
}

/// What was in these blocks is there again, or still.
fn both([room, held]: [Block<'static>; 2], [of_room, of_held]: [Inside; 2]) -> BothBlocks<Rooms> {
    (
        Erased { block: room, inside: of_room, _front: PhantomData },
        Erased { block: held, inside: of_held, _front: PhantomData },
    )
}
