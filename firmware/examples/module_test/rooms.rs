// SPDX-License-Identifier: GPL-3.0-only

//! The rooms of the open areas and their code, all in the arena. One part is kept at a time.

use core::{
    cell::{Cell, RefCell},
    ops::Deref,
};

use oxiflipper_firmware_modules::{LIST, Listed};
use oxiflipper_modules::Refusal;
use oxiflipper_ui::{Area, Door, Loads, Memory, PartId, Registry, Stays, oxi::ProblemCode};

use crate::{
    Stored,
    arena::{Arena, Place},
    device::areas::Areas,
    loader::{Loaded, Module},
    made,
};

pub struct Store {
    pub arena: Arena,
    /// Without it, all code is that in flash.
    pub is_on_card: Cell<bool>,
    pub loads: Cell<u32>,
    here: RefCell<Option<Loaded<'static>>>,
}

impl Store {
    pub const fn new(arena: Arena) -> Self {
        Self { arena, is_on_card: Cell::new(false), loads: Cell::new(0), here: RefCell::new(None) }
    }

    fn find(&self, area: &str, number: u8) -> Option<&'static Listed> {
        Listed::of(area, number).filter(|_| self.is_on_card.get())
    }

    /// The part that is there, for a work that it does.
    pub fn code(&self) -> Option<Loaded<'static>> {
        self.here.borrow().clone()
    }

    pub fn forget(&self) {
        *self.here.borrow_mut() = None;
    }

    /// Loads what somebody waits for.
    pub async fn bring(&'static self, part: PartId) -> Result<(), ProblemCode> {
        let name = Areas::CARDS[usize::from(part.area)].name;
        let what = self.find(name, part.part).ok_or(ProblemCode::NotFound)?;
        self.forget();
        let part = self.arena.load(&made::MANIFEST, what, &mut Stored::new(what)).await;
        *self.here.borrow_mut() = Some(part.map_err(|_| ProblemCode::Failed)?);
        self.loads.set(self.loads.get() + 1);
        Ok(())
    }

    /// Whether another part has no room beside the one that is there, which goes on as before.
    pub async fn is_full(&self) -> bool {
        let Some(here) = self.code() else { return false };
        let free = self.arena.free();
        for other in LIST.iter().filter(|other| *other != here.what()) {
            let refused = self.arena.load(&made::MANIFEST, other, &mut Stored::new(other)).await;
            if !matches!(refused, Err(Refusal::NoRoom)) {
                return false;
            }
        }
        self.arena.free() == free
    }
}

/// What the shell gets of it.
#[derive(Clone, Copy)]
pub struct Rooms(pub &'static Store);

pub enum Code<A: Area> {
    Flash(&'static dyn Door<A>),
    Card(Module<'static, A>),
}

impl<A: Area> Deref for Code<A> {
    type Target = dyn Door<A>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Flash(door) => *door,
            Self::Card(module) => &**module,
        }
    }
}

impl Memory for Rooms {
    type Place<T: Stays> = Place<'static, T>;
    type Away<T: Stays> = Place<'static, T>;
    type Code<A: Area> = Code<A>;

    fn place<T: Stays + Default>(&mut self) -> Option<Self::Place<T>> {
        self.0.arena.place(|place| place.write(T::default()))
    }

    fn code<A: Area>(&mut self, part: PartId) -> Loads<Code<A>> {
        let Some(what) = self.0.find(A::CARD.name, part.part) else {
            return Loads::Here(Code::Flash(A::code(part.part)));
        };
        let here = self.0.code().filter(|here| here.what() == what);
        here.and_then(Loaded::of).map_or(Loads::Waits, |module| Loads::Here(Code::Card(module)))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Self::Place<T>,
        held: Self::Place<U>,
    ) -> Result<(Self::Away<T>, Self::Away<U>), (Self::Place<T>, Self::Place<U>)> {
        Err((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Self::Away<T>,
        held: Self::Away<U>,
    ) -> Option<(Self::Place<T>, Self::Place<U>)> {
        Some((room, held))
    }
}
