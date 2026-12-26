// SPDX-License-Identifier: GPL-3.0-only

//! Where the open areas and their code are: in the arena, for as long as there is room, and else on the card.
//! `oxiflipper_modules` says what stays and what goes, and here it gets its types.

use core::{
    alloc::Layout,
    future::poll_fn,
    marker::PhantomData,
    mem::{MaybeUninit, needs_drop},
    ops::{Deref, DerefMut},
};

use oxiflipper_firmware_modules::{Job, Listed, Works};
use oxiflipper_modules::{self as modules, Lack, Manifest, Refusal, Trouble};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Area, Door, Memory, NotHere, PartId, Stays, card_code, oxi::ProblemCode};

use crate::{
    arena::{Arena, Block},
    loader::{Doing, Module},
};

type Store = modules::Store<&'static Arena, Error>;

/// Whoever has the card runs its [`Store::run`], and whoever has the shell gives it a [`Rooms`] and all of its news.
pub struct Shelves(pub Store);

/// The memory of the shell.
pub struct Rooms(pub &'static Shelves);

/// A value in a block of the arena, which is free again when this is dropped.
pub struct Room<T> {
    block: Block<'static>,
    _value: PhantomData<T>,
}

/// One of the two things that an area left when it made room. The store has both under one number, which is with the first
/// one.
pub struct Away<T> {
    number: Option<(&'static Store, modules::Away)>,
    _value: PhantomData<T>,
}

/// The screens of a part, wherever that is.
pub enum Code<A: Area> {
    Flash(&'static dyn Door<A>),
    Card(Module<A>),
}

impl Shelves {
    /// Takes the arena, so there is one of them. Apart from who asks, which would keep the room for it on the stack.
    #[inline(never)]
    pub fn start(manifest: &'static Manifest) -> &'static Self {
        let arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
        defmt::unwrap!(cortex_m::singleton!(: Shelves = Shelves(Store::new(arena, manifest))))
    }

    /// For the shell: something came, or does not come, and why.
    pub async fn news(&self) -> Result<(), ProblemCode> {
        poll_fn(|context| self.0.poll_news(context)).await.map_err(code)
    }

    /// Begins a work of a part whose screens are open, and gives nothing when there is no memory for what it has while it
    /// goes on.
    #[allow(dead_code, reason = "nobody does the works of the areas yet")]
    pub fn begin<'j, A: Works>(&self, part: u8, job: Job<'j, A>) -> Option<Doing<'j>> {
        let part = self.0.find(Listed::of(A::CARD.name, part)?.file)?;
        let module = self.0.code_here(part)?.of::<A>()?;
        let place = self.0.block_now(module.room()?)?;
        Some(module.begin(place, job))
    }
}

/// What is said of it to a person or to a program.
fn code(trouble: Trouble<Error>) -> ProblemCode {
    match trouble {
        Trouble::Code(refusal) => match refusal {
            Refusal::Unknown => ProblemCode::NotFound,
            Refusal::OtherBuild(_) => ProblemCode::Unsupported,
            Refusal::Cut => ProblemCode::Damaged,
            Refusal::Changed => ProblemCode::Changed,
            Refusal::NoRoom => ProblemCode::Failed,
            Refusal::Unread(error) => card_code(error),
        },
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

impl<T> Room<T> {
    /// Most values are written in place, but some are on the stack for a moment. So each type has a frame of its own.
    #[inline(never)]
    fn new(block: Block<'static>) -> Self
    where
        T: Default,
    {
        const { assert!(!needs_drop::<T>(), "nothing would drop it") }
        defmt::assert!(block.fits(Layout::new::<T>()));
        // SAFETY: the block has the size and the alignment of `T`, and nobody else has an address of it.
        unsafe { block.start().cast::<MaybeUninit<T>>().as_mut() }.write(T::default());
        Self { block, _value: PhantomData }
    }
}

impl<T> Deref for Room<T> {
    type Target = T;

    fn deref(&self) -> &T {
        // SAFETY: the value was put there by `Room::new`, or its bytes came back as they were, which is what `Stays` allows.
        // The block is nobody else's, and stays where it is for as long as `self`.
        unsafe { self.block.start().cast().as_ref() }
    }
}

impl<T> DerefMut for Room<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as in `deref`, and `self` is borrowed for as long as the value.
        unsafe { self.block.start().cast().as_mut() }
    }
}

impl<T> Drop for Away<T> {
    fn drop(&mut self) {
        if let Some((store, away)) = self.number.take() {
            store.forget(away);
        }
    }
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
    type Place<T: Stays> = Room<T>;
    type Away<T: Stays> = Away<T>;
    type Code<A: Area> = Code<A>;

    fn place<T: Stays + Default>(&mut self) -> Result<Room<T>, NotHere> {
        self.0.0.block(Layout::new::<T>()).map(Room::new).map_err(|lack| Missing::from(lack).0)
    }

    /// It is asked for as the device starts, and where not even that has room there is nothing to show.
    fn first<T: Stays + Default>(&mut self) -> Room<T> {
        defmt::unwrap!(self.place().ok())
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<Code<A>, NotHere> {
        // It is known as this is compiled, so the flash has nothing of what is on the card.
        if const { !Listed::has_area(A::CARD.name) } {
            return Ok(Code::Flash(A::code(part.part)));
        }
        let listed = Listed::of(A::CARD.name, part.part).and_then(|part| self.0.0.find(part.file));
        let listed = listed.ok_or(NotHere::Not(ProblemCode::NotFound))?;
        let loaded = self.0.0.code(listed).map_err(|lack| Missing::from(lack).0)?;
        loaded.of().map(Code::Card).ok_or(NotHere::Not(ProblemCode::Failed))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Room<T>,
        held: Room<U>,
    ) -> Result<(Away<T>, Away<U>), (Room<T>, Room<U>)> {
        match self.0.0.put_away([room.block, held.block]) {
            Ok(away) => {
                let number = Some((&self.0.0, away));
                Ok((Away { number, _value: PhantomData }, Away { number: None, _value: PhantomData }))
            }
            Err([room, held]) => Err(rooms(room, held)),
        }
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        mut room: Away<T>,
        held: Away<U>,
    ) -> Result<(Room<T>, Room<U>), ((Away<T>, Away<U>), NotHere)> {
        let Some((store, away)) = room.number.take() else {
            return Err(((room, held), NotHere::Not(ProblemCode::Failed)));
        };
        match store.bring_back(away, [Layout::new::<T>(), Layout::new::<U>()]) {
            Ok([first, second]) => Ok(rooms(first, second)),
            Err((away, lack)) => {
                room.number = Some((store, away));
                Err(((room, held), Missing::from(lack).0))
            }
        }
    }
}

/// Both blocks have a value of these types: what was in them, or what came back.
fn rooms<T, U>(room: Block<'static>, held: Block<'static>) -> (Room<T>, Room<U>) {
    (Room { block: room, _value: PhantomData }, Room { block: held, _value: PhantomData })
}
