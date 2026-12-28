// SPDX-License-Identifier: GPL-3.0-only

//! The code of the open areas, which comes from the files. Their rooms are where those of the device are. One part is kept at
//! a time.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    ops::Deref,
};

use oxiflipper_firmware_modules::Listed;
use oxiflipper_modules::Refusal;
use oxiflipper_ui::{Area, Door, Memory, NotHere, Own, PartId, Registry, Stays, oxi::ProblemCode};

use crate::{
    Stored,
    arena::Arena,
    device::areas::Areas,
    loader::{Loaded, Module},
    made, opened,
    rooms::{Room, Rooms},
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

    /// Whether another part is refused when the largest gap beside the one that is there is taken too, and that one goes on
    /// as before.
    pub async fn is_full(&self) -> bool {
        let Some(here) = self.code() else { return false };
        let largest = (0..).map_while(|number| self.arena.gap(number)).map(|gap| gap.len()).max().unwrap_or(0);
        let _rest = Layout::from_size_align(largest, 1).ok().and_then(|rest| self.arena.block(rest));
        let free = self.arena.free();
        for other in opened().filter(|other| *other != here.what()) {
            let refused = self.arena.load(&made::MANIFEST, other, &mut Stored::new(other)).await;
            if !matches!(refused, Err(Refusal::NoRoom)) {
                return false;
            }
        }
        self.arena.free() == free
    }
}

/// What the shell gets of it.
pub struct Lent(pub &'static Store);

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

impl Memory for Lent {
    type Place<T: Stays> = Room<T>;
    type Away<T: Stays> = Room<T>;
    type Code<A: Area> = Code<A>;
    type Extra<T: Stays + Default> = Own<T>;

    fn place<T: Stays + Default>(&mut self) -> Result<Self::Place<T>, NotHere> {
        Rooms(&self.0.arena).place()
    }

    fn first<T: Stays + Default>(&mut self) -> Self::Place<T> {
        Rooms(&self.0.arena).first()
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<Code<A>, NotHere> {
        let Some(what) = self.0.find(A::CARD.name, part.part) else {
            return Ok(Code::Flash(A::code(part.part)));
        };
        let here = self.0.code().filter(|here| here.what() == what);
        here.and_then(Loaded::of).map(Code::Card).ok_or(NotHere::Waits)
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
    ) -> Result<(Room<T>, Room<U>), ((Room<T>, Room<U>), NotHere)> {
        Ok((room, held))
    }
}
