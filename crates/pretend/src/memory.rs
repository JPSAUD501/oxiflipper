// SPDX-License-Identifier: GPL-3.0-only

use std::{
    cell::{Cell, RefCell},
    ops::Deref,
    rc::Rc,
};

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Area, Door, Memory, NotHere, PartId, Stays};

/// The memory of a computer, for the areas that are open: there is always room for one more, and all of the code is in the
/// program. A test may have the code come from a [slow](Heap::is_slow) card. Its clones are the same memory.
#[derive(Clone, Default)]
pub struct Heap(Rc<Cell<Codes>>);

#[derive(Clone, Copy, Default)]
enum Codes {
    #[default]
    All,
    /// There is room for one part.
    One(Option<PartId>),
}

impl Heap {
    /// From now on the code of a part is only there once it [came](Heap::comes).
    pub fn is_slow(&self) {
        self.0.set(Codes::One(None));
    }

    /// In the place of the one before.
    pub fn comes(&self, part: PartId) {
        self.0.set(Codes::One(Some(part)));
    }
}

impl Memory for Heap {
    type Place<T: Stays> = Box<T>;
    type Away<T: Stays> = Box<T>;
    type Code<A: Area> = &'static dyn Door<A>;

    fn place<T: Stays + Default>(&mut self) -> Result<Box<T>, NotHere> {
        Ok(Box::default())
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<&'static dyn Door<A>, NotHere> {
        match self.0.get() {
            Codes::One(there) if there != Some(part) => Err(NotHere::Waits),
            _ => Ok(A::code(part.part)),
        }
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Box<T>,
        held: Box<U>,
    ) -> Result<(Box<T>, Box<U>), (Box<T>, Box<U>)> {
        Ok((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Box<T>,
        held: Box<U>,
    ) -> Result<(Box<T>, Box<U>), ((Box<T>, Box<U>), NotHere)> {
        Ok((room, held))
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
        let (part, _) = inside.comes.get().filter(|(_, since)| now.wrapping_sub(*since) >= inside.takes.get())?;
        inside.comes.set(None);
        let trouble = inside.is_out.get().then_some(ProblemCode::NoCard).or(inside.breaks.get());
        Some(trouble.map_or_else(
            || {
                inside.codes.borrow_mut().push((part, Rc::default()));
                Ok(())
            },
            Err,
        ))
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
pub struct Code<A: Area> {
    door: &'static dyn Door<A>,
    _is_in_use: Rc<()>,
}

impl<A: Area> Deref for Code<A> {
    type Target = dyn Door<A>;

    fn deref(&self) -> &Self::Target {
        self.door
    }
}

impl Memory for Small {
    type Place<T: Stays> = Box<T>;
    type Away<T: Stays> = Box<T>;
    type Code<A: Area> = Code<A>;

    fn place<T: Stays + Default>(&mut self) -> Result<Box<T>, NotHere> {
        Ok(Box::default())
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<Code<A>, NotHere> {
        self.find(part).map(|is_in_use| Code { door: A::code(part.part), _is_in_use: is_in_use })
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Box<T>,
        held: Box<U>,
    ) -> Result<(Box<T>, Box<U>), (Box<T>, Box<U>)> {
        if self.0.is_out.get() { Err((room, held)) } else { Ok((room, held)) }
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Box<T>,
        held: Box<U>,
    ) -> Result<(Box<T>, Box<U>), ((Box<T>, Box<U>), NotHere)> {
        if self.0.is_out.get() { Err(((room, held), NotHere::Not(ProblemCode::NoCard))) } else { Ok((room, held)) }
    }
}
