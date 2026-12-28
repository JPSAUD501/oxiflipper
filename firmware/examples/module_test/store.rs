// SPDX-License-Identifier: GPL-3.0-only

//! The code of the open areas, which comes from the files. Their rooms are where those of the device are. One part is kept at
//! a time.

use core::{
    alloc::Layout,
    cell::{Cell, RefCell},
    convert::Infallible,
    ops::Deref,
};

use oxiflipper_firmware_modules::{Listed, Marked, Seen};
use oxiflipper_modules::Refusal;
use oxiflipper_ui::{Area, BothBlocks, Front, Gate, Memory, NotHere, PartId, Registry, Shape, Stays, oxi::ProblemCode};

use crate::{
    Stored,
    arena::Arena,
    device::areas::Areas,
    loader::Loaded,
    made, opened,
    rooms::{Erased, Found, Room, Rooms},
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

pub enum Code {
    Flash(&'static dyn Gate<Marked>),
    Card(Loaded<'static>),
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

impl Memory for Lent {
    type Cases = Marked;
    type Place<T: Stays> = Room<T>;
    type Block<H: Stays + Default> = Erased<H>;
    type Away = Infallible;
    type Code = Code;
    type Found<R: Registry> = R::Found;
    type Parcel<R: Registry> = Found<R>;

    const IN_PROGRAM: Option<&'static [&'static str]> = None;

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        Rooms(&self.0.arena).place()
    }

    fn first<T: Stays + Default>(&mut self) -> Room<T> {
        Rooms(&self.0.arena).first()
    }

    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Erased<H>, NotHere> {
        Rooms(&self.0.arena).block(shape)
    }

    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Erased<H> {
        Rooms(&self.0.arena).first_block(shape)
    }

    fn held<A: Area>(block: Erased<()>) -> Result<Room<A::Held>, Erased<()>> {
        Rooms::held::<A>(block)
    }

    fn block_of<A: Area>(held: Room<A::Held>) -> Erased<()> {
        Rooms::block_of::<A>(held)
    }

    fn see_found<R: Registry>(found: &R::Found) -> Seen<'_> {
        Rooms::see_found::<R>(found)
    }

    fn parcel<R: Registry>(found: R::Found) -> Found<R> {
        Rooms::parcel::<R>(found)
    }

    fn code(&mut self, part: PartId, gate: Option<&'static dyn Gate<Marked>>) -> Result<Code, NotHere> {
        let Some(what) = self.0.find(Areas::CARDS[usize::from(part.area)].name, part.part) else {
            return gate.map(Code::Flash).ok_or(NotHere::Not(ProblemCode::NotFound));
        };
        self.0.code().filter(|here| here.what() == what).map(Code::Card).ok_or(NotHere::Waits)
    }

    fn always(gate: &'static dyn Gate<Marked>) -> Code {
        Code::Flash(gate)
    }

    fn put_away(&mut self, room: Erased<Front>, held: Erased<()>) -> Result<Infallible, BothBlocks<Self>> {
        Err((room, held))
    }

    fn bring_back(&mut self, away: Infallible) -> Result<BothBlocks<Self>, (Infallible, NotHere)> {
        match away {}
    }
}
