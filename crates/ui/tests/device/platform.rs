// SPDX-License-Identifier: GPL-3.0-only

//! The memory of a small device, which a test makes as small as it wants, with code that comes when the test says so.

use std::{
    cell::{Cell, RefCell},
    ops::{Deref, DerefMut},
    rc::Rc,
};

use oxiflipper_ui::{Area, Door, Loads, Memory, PartId, Stays};

/// Its clones are the same memory.
#[derive(Clone)]
pub struct Platform(Rc<Inside>);

struct Inside {
    /// Each one that is in use has a clone.
    codes: Rc<()>,
    most_codes: Cell<usize>,
    has_card: Cell<bool>,
    /// Only these are there, and any other one is on its way. Without a list all of them are.
    there: RefCell<Option<Vec<PartId>>>,
}

impl Default for Platform {
    fn default() -> Self {
        Self(Rc::new(Inside {
            codes: Rc::default(),
            most_codes: Cell::new(usize::MAX),
            has_card: Cell::new(true),
            there: RefCell::new(None),
        }))
    }
}

impl Platform {
    pub fn has_card(&self, has_card: bool) {
        self.0.has_card.set(has_card);
    }

    pub fn most_codes(&self, count: usize) {
        self.0.most_codes.set(count);
    }

    /// From now on no part is there before it [comes](Platform::comes).
    pub fn is_slow(&self) {
        *self.0.there.borrow_mut() = Some(Vec::new());
    }

    pub fn comes(&self, part: PartId) {
        if let Some(there) = &mut *self.0.there.borrow_mut() {
            there.push(part);
        }
    }
}

pub struct Place<T>(Box<T>);

impl<T> Deref for Place<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Place<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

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

impl Memory for Platform {
    type Place<T: Stays> = Place<T>;
    type Away<T: Stays> = Box<T>;
    type Code<A: Area> = Code<A>;

    fn place<T: Stays + Default>(&mut self) -> Option<Place<T>> {
        Some(Place(Box::default()))
    }

    fn first<T: Stays + Default>(&mut self) -> Place<T> {
        Place(Box::default())
    }

    fn code<A: Area>(&mut self, part: PartId) -> Loads<Code<A>> {
        if self.0.there.borrow().as_ref().is_some_and(|there| !there.contains(&part)) {
            return Loads::Waits;
        }
        if Rc::strong_count(&self.0.codes) > self.0.most_codes.get() {
            return Loads::NoRoom;
        }
        Loads::Here(Code { door: A::code(part.part), _is_in_use: self.0.codes.clone() })
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Place<T>,
        held: Place<U>,
    ) -> Result<(Box<T>, Box<U>), (Place<T>, Place<U>)> {
        if self.0.has_card.get() { Ok((room.0, held.0)) } else { Err((room, held)) }
    }

    fn bring_back<T: Stays, U: Stays>(&mut self, room: Box<T>, held: Box<U>) -> Option<(Place<T>, Place<U>)> {
        self.0.has_card.get().then_some((Place(room), Place(held)))
    }
}
