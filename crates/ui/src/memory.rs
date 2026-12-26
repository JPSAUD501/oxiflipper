// SPDX-License-Identifier: GPL-3.0-only

//! What the platform gives to the areas that are open: a place for each, as large as that area says, and its code.

use core::ops::{Deref, DerefMut};
use oxiflipper_stays::Stays;

use oxiflipper_protocol::oxi::ProblemCode;

use crate::{area::Area, door::Door};

/// Where the open areas are, and where their code comes from. The device has a piece of its memory for both, and reads
/// parts from the card. A computer has as much as it wants, and all of the code.
///
/// It answers at once, and what has to come from the card or to go there first [waits](NotHere::Waits). Before it says that
/// there is no room, it lets go of what nobody uses: code that it kept for the next time. What is in use is given up by the
/// [`System`](crate::System), which knows what the person sees, and then asks again.
pub trait Memory: Sized + 'static {
    /// It is nobody else's, and the memory is free again when it is dropped.
    type Place<T: Stays>: DerefMut<Target = T> + 'static;
    /// Such a place whose value is on the card, with nothing of it in memory.
    type Away<T: Stays>: 'static;
    /// The code stays for as long as this is there.
    type Code<A: Area>: Deref<Target = dyn Door<A>> + 'static;

    /// A place as large as this type, with its empty value made in there.
    fn place<T: Stays + Default>(&mut self) -> Result<Self::Place<T>, NotHere>;

    /// To ask again for what is on its way changes nothing. What came is kept at least until something else is asked for.
    fn code<A: Area>(&mut self, part: PartId) -> Result<Self::Code<A>, NotHere>;

    /// Puts what an area knows, and what its works keep, on the card as it is, byte for byte. [`Stays`] allows for that, for
    /// as long as this firmware runs. It gives both back when it cannot. Whoever wants the room before all of it is written
    /// waits.
    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Self::Place<T>,
        held: Self::Place<U>,
    ) -> Result<BothAway<Self, T, U>, BothHere<Self, T, U>>;

    /// What cannot come now stays where it is, so nothing is lost while the card is out.
    #[expect(clippy::type_complexity, reason = "it is what it was given, or both of it again and why")]
    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Self::Away<T>,
        held: Self::Away<U>,
    ) -> Result<BothHere<Self, T, U>, (BothAway<Self, T, U>, NotHere)>;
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

/// Why something is not there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotHere {
    /// It is on its way. One part is loaded at a time: another one that is asked for takes its place. Once it is there, or
    /// once it is clear that it does not come, [`Shell::arrived`](crate::Shell::arrived) says so.
    Waits,
    NoRoom,
    /// It does not come, and why: no card, a part that is not on it, one that is damaged, or one of another firmware, which
    /// is [`ProblemCode::Unsupported`].
    Not(ProblemCode),
}

/// For the first screen of the device, which is in the program itself, with its code.
pub struct Inline;

/// The value itself, as a place.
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

    fn place<T: Stays + Default>(&mut self) -> Result<Own<T>, NotHere> {
        Ok(Own(T::default()))
    }

    fn code<A: Area>(&mut self, part: PartId) -> Result<&'static dyn Door<A>, NotHere> {
        Ok(A::code(part.part))
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Own<T>,
        held: Own<U>,
    ) -> Result<(Own<T>, Own<U>), (Own<T>, Own<U>)> {
        Err((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(
        &mut self,
        room: Own<T>,
        held: Own<U>,
    ) -> Result<(Own<T>, Own<U>), ((Own<T>, Own<U>), NotHere)> {
        Ok((room, held))
    }
}
