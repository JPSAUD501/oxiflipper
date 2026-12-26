// SPDX-License-Identifier: GPL-3.0-only

//! What the platform gives to the areas that are open: a place for each, as large as that area says, and its code.

use core::ops::{Deref, DerefMut};
use oxiflipper_stays::Stays;

use oxiflipper_protocol::oxi::ProblemCode;

use crate::{area::Area, door::Door};

/// Where the open areas are, and where their code comes from. The device has a piece of its memory for both, and reads
/// parts from the card. A computer has as much as it wants, and all of the code.
///
/// It answers at once. Before it says that there is no room, it lets go of what nobody uses: code that it kept for the
/// next time. What is in use is given up by the [`System`](crate::System), which knows what the person sees, and then asks
/// again.
pub trait Memory: Sized + 'static {
    /// It is nobody else's, and the memory is free again when it is dropped.
    type Place<T: Stays>: DerefMut<Target = T> + 'static;
    /// Such a place whose value is on the card, with nothing of it in memory.
    type Away<T: Stays>: 'static;
    /// The code stays for as long as this is there.
    type Code<A: Area>: Deref<Target = dyn Door<A>> + 'static;
    /// What only an area over the first screen needs in its room: [`Own`] where these open, and `()` for the first screen,
    /// whose code never goes and which wants no work beside it.
    type Extra<T: Stays + Default>: Perhaps<T>;

    /// A place as large as this type, with its empty value made in there. None when there is no room.
    fn place<T: Stays + Default>(&mut self) -> Option<Self::Place<T>>;

    fn code<A: Area>(&mut self, part: PartId) -> Loads<Self::Code<A>>;

    /// Puts what an area knows, and what its works keep, on the card as it is, byte for byte. [`Stays`] allows for that, for
    /// as long as this firmware runs. It gives both back when it cannot.
    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Self::Place<T>,
        held: Self::Place<U>,
    ) -> Result<BothAway<Self, T, U>, BothHere<Self, T, U>>;

    /// None when the card with it is gone.
    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Self::Away<T>,
        held: Self::Away<U>,
    ) -> Option<BothHere<Self, T, U>>;
}

/// What an area knows, and what its works keep.
type BothHere<M, T, U> = (<M as Memory>::Place<T>, <M as Memory>::Place<U>);
type BothAway<M, T, U> = (<M as Memory>::Away<T>, <M as Memory>::Away<U>);

/// One part of one area. The numbers are those of this build: a module of another one never opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct PartId {
    /// Its line in the registry.
    pub area: u8,
    /// Which of its [`PARTS`](Area::PARTS).
    pub part: u8,
}

/// What came of asking for code.
pub enum Loads<C> {
    Here(C),
    /// It is on its way from the card. One is loaded at a time: another one that is asked for takes its place. Once it is
    /// there, or once it is clear that it does not come, [`Shell::arrived`](crate::Shell::arrived) says so.
    Waits,
    NoRoom,
    Not(ProblemCode),
}

/// For the first screen of the device, which is in the program itself, with its code.
pub struct Inline;

/// A value, or a type in its place that takes no memory because it is never there.
pub trait Perhaps<T>: Stays + Default {
    fn get(&self) -> Option<&T>;
    fn get_mut(&mut self) -> Option<&mut T>;
}

impl<T: Stays + Default> Perhaps<T> for Own<T> {
    fn get(&self) -> Option<&T> {
        Some(self)
    }

    fn get_mut(&mut self) -> Option<&mut T> {
        Some(self)
    }
}

impl<T> Perhaps<T> for () {
    fn get(&self) -> Option<&T> {
        None
    }

    fn get_mut(&mut self) -> Option<&mut T> {
        None
    }
}

/// The value itself, as a place.
#[derive(Default, Stays)]
pub struct Own<T>(T);

impl<T> Own<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self(value)
    }
}

impl<T> Deref for Own<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Own<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl Memory for Inline {
    type Place<T: Stays> = Own<T>;
    type Away<T: Stays> = Own<T>;
    type Code<A: Area> = &'static dyn Door<A>;
    type Extra<T: Stays + Default> = ();

    fn place<T: Stays + Default>(&mut self) -> Option<Own<T>> {
        Some(Own(T::default()))
    }

    fn code<A: Area>(&mut self, part: PartId) -> Loads<&'static dyn Door<A>> {
        Loads::Here(A::code(part.part))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Own<T>,
        held: Own<U>,
    ) -> Result<(Own<T>, Own<U>), (Own<T>, Own<U>)> {
        Err((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(&mut self, room: Own<T>, held: Own<U>) -> Option<(Own<T>, Own<U>)> {
        Some((room, held))
    }
}
