// SPDX-License-Identifier: GPL-3.0-only

use std::{
    any::Any,
    cell::{Cell, RefCell},
    mem,
    ops::Deref,
    rc::Rc,
};

use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Area, Block, BothBlocks as Both, Cases, Found, Front, Gate, Library, Memory, NotHere, OfAll as _, Opened, Packs,
    PartId, Registry, Row, Shape, Sort, Stays, Wanted,
};

/// The values of the areas on a computer, which knows the type of each.
pub enum Typed {}

/// See [`Cases::Lent`].
pub enum Lent<'a> {
    Value(&'a mut dyn Any),
    /// It can be another one, or none. What is only looked at has more than one owner.
    Place(&'a mut Rc<dyn Any>),
}

fn nothing() -> Rc<dyn Any> {
    Rc::new(())
}

impl Cases for Typed {
    type Seen<'a> = &'a dyn Any;
    type Lent<'a> = Lent<'a>;

    fn see<A: Area, S: Sort>(value: &S::Of<A>) -> &dyn Any {
        value
    }

    fn look<A: Area, S: Sort>(seen: Self::Seen<'_>) -> Option<&S::Of<A>> {
        seen.downcast_ref()
    }

    fn lend<A: Area, S: Sort>(value: &mut S::Of<A>) -> Lent<'_> {
        Lent::Value(value)
    }

    fn open<A: Area, S: Sort>(lent: Self::Lent<'_>) -> Option<&mut S::Of<A>> {
        match lent {
            Lent::Value(value) => value.downcast_mut(),
            Lent::Place(place) => Rc::get_mut(place)?.downcast_mut(),
        }
    }

    fn begin<A: Area, S: Sort>(place: Self::Lent<'_>)
    where
        S::Of<A>: Default,
    {
        match place {
            Lent::Place(place) => *place = Rc::new(<S::Of<A>>::default()),
            Lent::Value(_) => panic!("it is no place for another value"),
        }
    }

    fn take<A: Area, S: Sort>(parcel: Self::Lent<'_>) -> Option<S::Of<A>> {
        match parcel {
            Lent::Place(place) if place.is::<S::Of<A>>() => owned(mem::replace(place, nothing())).ok(),
            _ => None,
        }
    }

    fn give<A: Area, S: Sort>(value: S::Of<A>, to: &mut dyn FnMut(Lent<'_>)) {
        to(Lent::Place(&mut (Rc::new(value) as Rc<dyn Any>)));
    }

    fn peek<'a>(lent: &'a Self::Lent<'_>) -> &'a dyn Any {
        match lent {
            Lent::Value(value) => *value,
            Lent::Place(place) => &***place,
        }
    }
}

/// The value, when it is one of these and nobody else has it.
fn owned<T: 'static>(value: Rc<dyn Any>) -> Result<T, Rc<dyn Any>> {
    if Rc::strong_count(&value) > 1 {
        return Err(value);
    }
    value.downcast().map(|value| Rc::into_inner(value).expect("it has one owner"))
}

/// Puts a value in a box.
struct InBox;

impl Packs for InBox {
    type Packed = Rc<dyn Any>;

    fn pack<A: Area, S: Sort>(self, value: S::Of<A>) -> Rc<dyn Any> {
        Rc::new(value)
    }
}

/// A place for the values of an area.
pub struct Boxed<H> {
    front: H,
    first: Rc<dyn Any>,
    row: Vec<Option<Rc<dyn Any>>>,
}

impl<H: Default> Boxed<H> {
    fn new(shape: &Shape) -> Self {
        Self { front: H::default(), first: nothing(), row: vec![None; shape.count.into()] }
    }
}

/// What is behind the first value.
pub struct Values<'a>(&'a mut [Option<Rc<dyn Any>>]);

impl<H: 'static> Block<H, Typed> for Boxed<H> {
    type Row<'a> = Values<'a>;

    fn front(&self) -> &H {
        &self.front
    }

    fn first(&self) -> &dyn Any {
        &*self.first
    }

    fn one(&self, at: usize) -> Option<&dyn Any> {
        self.row[at].as_deref()
    }

    fn open(&mut self) -> Opened<'_, H, Typed, Values<'_>> {
        let Self { front, first, row } = self;
        Opened { front, first: Lent::Place(first), row: Values(row) }
    }
}

impl Row<Typed> for Values<'_> {
    fn one(&self, at: usize) -> Option<&dyn Any> {
        self.0[at].as_deref()
    }

    fn keep(&mut self, at: usize, value: Lent<'_>) {
        let Lent::Place(value) = value else { panic!("nobody can keep what is only lent") };
        self.0[at] = Some(value.clone());
    }

    fn copy(&mut self, from: usize, to: usize) {
        self.0[to] = self.0[from].clone();
    }

    fn empty(&mut self, at: usize) {
        self.0[at] = None;
    }
}

fn held<A: Area>(Boxed { front, first, row }: Boxed<()>) -> Result<Box<A::Held>, Boxed<()>> {
    owned(first).map(Box::new).map_err(|first| Boxed { front, first, row })
}

fn block_of<A: Area>(held: Box<A::Held>) -> Boxed<()> {
    Boxed { front: (), first: Rc::<A::Held>::from(held), row: Vec::new() }
}

fn work_of<R: Registry>(area: u8, wanted: Wanted<'_, Typed, Line>) -> Option<R::Work> {
    match wanted {
        Wanted::Work(work) => R::work_of::<Typed>(work, area),
        Wanted::Lasts(what) => {
            let mut given = None;
            R::work_that_lasts::<Typed>(area, &what, &mut |work| given = R::work_of::<Typed>(Typed::peek(&work), area));
            given
        }
    }
}

/// The memory of a computer, for the areas that are open: there is always room for one more, and all of the code is in the
/// program.
#[derive(Clone, Copy, Default, Debug)]
pub struct Heap;

impl oxiflipper_ui::Typed for Heap {
    fn held<A: Area>(block: Boxed<()>) -> Result<Box<A::Held>, Boxed<()>> {
        held::<A>(block)
    }

    fn block_of<A: Area>(held: Box<A::Held>) -> Boxed<()> {
        block_of::<A>(held)
    }
}

impl Memory for Heap {
    type Cases = Typed;
    type Place<T: Stays> = Box<T>;
    type Block<H: Stays + Default> = Boxed<H>;
    type Away = Both<Self>;
    type Code = &'static dyn Gate<Typed>;
    type Work<R: Registry> = R::Work;
    type Found<R: Registry> = R::Found;
    type Held<R: Registry> = R::Held<Self>;
    type Path = Line;

    const LIBRARY: Library = Library::Parts;

    fn keep_path(&mut self, path: &Line) -> Line {
        path.clone()
    }

    fn place<T: Stays + Default>(&mut self) -> Result<Box<T>, NotHere> {
        Ok(Box::default())
    }

    fn first<T: Stays + Default>(&mut self) -> Box<T> {
        Box::default()
    }

    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Boxed<H>, NotHere> {
        Ok(Boxed::new(shape))
    }

    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Boxed<H> {
        Boxed::new(shape)
    }

    fn work<R: Registry>(&mut self, part: PartId, wanted: Wanted<'_, Typed, Line>) -> Option<R::Work> {
        work_of::<R>(part.area, wanted)
    }

    fn see<R: Registry>(found: &R::Found) -> Found<'_, Typed> {
        Found::Of(R::see_found::<Typed>(found))
    }

    fn open<R: Registry>(found: R::Found, to: &mut dyn FnMut(Lent<'_>)) {
        to(Lent::Place(&mut found.pack(InBox)));
    }

    fn lend<R: Registry>(block: Boxed<()>, area: u8) -> Result<R::Held<Self>, Boxed<()>> {
        R::held(block, area)
    }

    fn take_back<R: Registry>(held: R::Held<Self>) -> Boxed<()> {
        R::block_of(held)
    }

    fn code(
        &mut self,
        _: &'static str,
        _: PartId,
        gate: Option<&'static dyn Gate<Typed>>,
    ) -> Result<&'static dyn Gate<Typed>, NotHere> {
        gate.ok_or(NotHere::Not(ProblemCode::NotFound))
    }

    fn always(gate: &'static dyn Gate<Typed>) -> &'static dyn Gate<Typed> {
        gate
    }

    fn put_away(&mut self, room: Boxed<Front>, held: Boxed<()>) -> Result<Both<Self>, Both<Self>> {
        Ok((room, held))
    }

    fn bring_back(&mut self, away: Both<Self>) -> Result<Both<Self>, (Both<Self>, NotHere)> {
        Ok(away)
    }
}

/// The memory of a small device, whose code comes from a card that may be slow, or out. It is as good as [`Heap`] until a
/// test says otherwise. Its clones are the same memory.
#[derive(Clone, Default)]
pub struct Small(Rc<Inside>);

struct Inside {
    /// Where there is room for the code of this many parts.
    most_codes: Cell<usize>,
    /// How long one takes, in milliseconds.
    takes: Cell<u32>,
    breaks: Cell<Option<ProblemCode>>,
    is_out: Cell<bool>,
    now: Cell<u32>,
    /// Each that is in use has a clone.
    codes: RefCell<Vec<(PartId, Rc<()>)>>,
    /// Since when the one that is on its way is.
    comes: Cell<Option<(PartId, u32)>>,
    asked: RefCell<Vec<PartId>>,
}

impl Default for Inside {
    fn default() -> Self {
        Self {
            most_codes: Cell::new(usize::MAX),
            takes: Cell::default(),
            breaks: Cell::default(),
            is_out: Cell::default(),
            now: Cell::default(),
            codes: RefCell::default(),
            comes: Cell::default(),
            asked: RefCell::default(),
        }
    }
}

impl Small {
    pub fn has_card(&self, has_card: bool) {
        self.0.is_out.set(!has_card);
    }

    /// From now on there is only room for so much code. What is there already and in use stays.
    pub fn most_codes(&self, count: usize) {
        self.0.most_codes.set(count);
    }

    /// From now on code that is not there takes so long.
    pub fn takes(&self, milliseconds: u32) {
        self.0.takes.set(milliseconds);
    }

    /// From now on there is room for one part, and the next one is on its way until it [ends](Small::ends).
    pub fn waits(&self) {
        self.most_codes(1);
        self.takes(u32::MAX);
    }

    /// From now on code that comes from the card ends like this.
    pub fn breaks(&self, with: Option<ProblemCode>) {
        self.0.breaks.set(with);
    }

    /// Forgets the code that nobody uses.
    pub fn forget(&self) {
        self.0.codes.borrow_mut().retain(|(_, code)| Rc::strong_count(code) > 1);
    }

    /// Every part that was asked of the card, in order.
    pub fn asked(&self) -> Vec<PartId> {
        self.0.asked.borrow().clone()
    }

    /// What there is to tell the shell now: whether the code that was on its way came.
    pub fn news(&self, now: u32) -> Option<Result<(), ProblemCode>> {
        let inside = &self.0;
        inside.now.set(now);
        inside.comes.get().filter(|(_, since)| now.wrapping_sub(*since) >= inside.takes.get())?;
        Some(self.ends())
    }

    /// The same for the code that is on its way, however long it takes.
    pub fn ends(&self) -> Result<(), ProblemCode> {
        let inside = &self.0;
        let (part, _) = inside.comes.take().expect("something is on its way");
        if inside.is_out.get() {
            return Err(ProblemCode::NoCard);
        }
        if let Some(code) = inside.breaks.get() {
            return Err(code);
        }
        inside.codes.borrow_mut().push((part, Rc::default()));
        Ok(())
    }

    fn has_room(&self) -> bool {
        let mut codes = self.0.codes.borrow_mut();
        while codes.len() >= self.0.most_codes.get() {
            let Some(unused) = codes.iter().position(|(_, code)| Rc::strong_count(code) == 1) else { return false };
            codes.remove(unused);
        }
        true
    }

    fn find(&self, part: PartId) -> Result<Rc<()>, NotHere> {
        let inside = &self.0;
        if let Some((_, code)) = inside.codes.borrow().iter().find(|(id, _)| *id == part) {
            return Ok(code.clone());
        }
        if inside.comes.get().is_some_and(|(id, _)| id == part) {
            return Err(NotHere::Waits);
        }
        if inside.is_out.get() {
            return Err(NotHere::Not(ProblemCode::NoCard));
        }
        if !self.has_room() {
            return Err(NotHere::NoRoom);
        }
        inside.asked.borrow_mut().push(part);
        if inside.takes.get() > 0 {
            inside.comes.set(Some((part, inside.now.get())));
            return Err(NotHere::Waits);
        }
        if let Some(code) = inside.breaks.get() {
            return Err(NotHere::Not(code));
        }
        let code = Rc::default();
        inside.codes.borrow_mut().push((part, Rc::clone(&code)));
        Ok(code)
    }
}

/// The code of one part, in a [`Small`] memory.
pub struct Code {
    gate: &'static dyn Gate<Typed>,
    _is_in_use: Rc<()>,
}

impl Deref for Code {
    type Target = dyn Gate<Typed>;

    fn deref(&self) -> &Self::Target {
        self.gate
    }
}

impl oxiflipper_ui::Typed for Small {
    fn held<A: Area>(block: Boxed<()>) -> Result<Box<A::Held>, Boxed<()>> {
        held::<A>(block)
    }

    fn block_of<A: Area>(held: Box<A::Held>) -> Boxed<()> {
        block_of::<A>(held)
    }
}

impl Memory for Small {
    type Cases = Typed;
    type Place<T: Stays> = Box<T>;
    type Block<H: Stays + Default> = Boxed<H>;
    type Away = Both<Self>;
    type Code = Code;
    type Work<R: Registry> = R::Work;
    type Found<R: Registry> = R::Found;
    type Held<R: Registry> = R::Held<Self>;
    type Path = Line;

    const LIBRARY: Library = Library::Parts;

    fn keep_path(&mut self, path: &Line) -> Line {
        path.clone()
    }

    fn place<T: Stays + Default>(&mut self) -> Result<Box<T>, NotHere> {
        Ok(Box::default())
    }

    fn first<T: Stays + Default>(&mut self) -> Box<T> {
        Box::default()
    }

    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Boxed<H>, NotHere> {
        Ok(Boxed::new(shape))
    }

    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Boxed<H> {
        Boxed::new(shape)
    }

    fn work<R: Registry>(&mut self, part: PartId, wanted: Wanted<'_, Typed, Line>) -> Option<R::Work> {
        work_of::<R>(part.area, wanted)
    }

    fn see<R: Registry>(found: &R::Found) -> Found<'_, Typed> {
        Found::Of(R::see_found::<Typed>(found))
    }

    fn open<R: Registry>(found: R::Found, to: &mut dyn FnMut(Lent<'_>)) {
        to(Lent::Place(&mut found.pack(InBox)));
    }

    fn lend<R: Registry>(block: Boxed<()>, area: u8) -> Result<R::Held<Self>, Boxed<()>> {
        R::held(block, area)
    }

    fn take_back<R: Registry>(held: R::Held<Self>) -> Boxed<()> {
        R::block_of(held)
    }

    fn code(&mut self, _: &'static str, part: PartId, gate: Option<&'static dyn Gate<Typed>>) -> Result<Code, NotHere> {
        let gate = gate.ok_or(NotHere::Not(ProblemCode::NotFound))?;
        self.find(part).map(|is_in_use| Code { gate, _is_in_use: is_in_use })
    }

    fn always(gate: &'static dyn Gate<Typed>) -> Code {
        Code { gate, _is_in_use: Rc::default() }
    }

    fn put_away(&mut self, room: Boxed<Front>, held: Boxed<()>) -> Result<Both<Self>, Both<Self>> {
        if self.0.is_out.get() { Err((room, held)) } else { Ok((room, held)) }
    }

    fn bring_back(&mut self, away: Both<Self>) -> Result<Both<Self>, (Both<Self>, NotHere)> {
        if self.0.is_out.get() { Err((away, NotHere::Not(ProblemCode::NoCard))) } else { Ok(away) }
    }
}
