// SPDX-License-Identifier: GPL-3.0-only

//! What the platform gives to the areas that are open: a place for each, as large as that area says, and its code.

use core::ops::{Deref, DerefMut};

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_stays::Stays;

use crate::{
    area::Area,
    cases::{Block, Cases, Parcel, Shape},
    gate::Gate,
    seat::Front,
    system::Registry,
};

/// Where the open areas are, and where their code comes from. The device has a piece of its memory for both, and reads
/// parts from the card. A computer has as much as it wants, and all of the code.
///
/// It answers at once, and what has to come from the card or to go there first [waits](NotHere::Waits). Before it says that
/// there is no room, it lets go of what nobody uses: code that it kept for the next time. What is in use is given up by the
/// [`System`](crate::System), which knows what the person sees, and then asks again.
pub trait Memory: Sized + 'static {
    /// How it passes on what it has no type for.
    type Cases: Cases;
    /// It is nobody else's, and the memory is free again when it is dropped.
    type Place<T: Stays>: DerefMut<Target = T> + 'static;
    /// Such a place for the values of an area, which only the code of that area looks into.
    type Block<H: Stays + Default>: Block<H, Self::Cases>;
    /// What an open area has, on the card, with nothing of it in memory.
    type Away: 'static;
    /// The code stays for as long as this is there.
    type Code: Deref<Target = dyn Gate<Self::Cases>> + 'static;
    /// What a work found, as whoever does the works of these areas gives it.
    type Found<R: Registry>: 'static;
    /// The same, on its way to the screen that wants it.
    type Parcel<R: Registry>: Parcel<Self::Cases>;

    const LIBRARY: Library;

    /// A place as large as this type, with its empty value made in there.
    fn place<T: Stays + Default>(&mut self) -> Result<Self::Place<T>, NotHere>;

    /// The place of what the shell has for as long as the device is on. It is asked for as that starts, before all others,
    /// and there is no other answer.
    fn first<T: Stays + Default>(&mut self) -> Self::Place<T>;

    /// Memory of this shape, with no value in there yet.
    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Self::Block<H>, NotHere>;

    /// The same for the first screen of the device, as [`Memory::first`].
    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Self::Block<H>;

    /// For whoever does the works of an area and knows which it is. It is given back when it is of another one.
    fn held<A: Area>(block: Self::Block<()>) -> Result<Self::Place<A::Held>, Self::Block<()>>;
    fn block_of<A: Area>(held: Self::Place<A::Held>) -> Self::Block<()>;

    fn see_found<R: Registry>(found: &Self::Found<R>) -> <Self::Cases as Cases>::Seen<'_>;
    fn parcel<R: Registry>(found: Self::Found<R>) -> Self::Parcel<R>;

    /// To ask again for what is on its way changes nothing. What came is kept at least until something else is asked for.
    /// `area` is its name, and `gate` is the code itself, when it is in the program.
    fn code(
        &mut self,
        area: &'static str,
        part: PartId,
        gate: Option<&'static dyn Gate<Self::Cases>>,
    ) -> Result<Self::Code, NotHere>;

    /// The code of the first screen, which never goes.
    fn always(gate: &'static dyn Gate<Self::Cases>) -> Self::Code;

    /// Puts what an area knows, and what its works keep, on the card as it is, byte for byte. [`Stays`] allows for that, for
    /// as long as this firmware runs. It gives both back when it cannot. Whoever wants the room before all of it is written
    /// waits.
    fn put_away(&mut self, room: Self::Block<Front>, held: Self::Block<()>) -> Result<Self::Away, Both<Self>>;

    /// What cannot come now stays where it is, so nothing is lost while the card is out.
    fn bring_back(&mut self, away: Self::Away) -> Result<Both<Self>, (Self::Away, NotHere)>;
}

/// What an area knows, and what its works keep.
pub type Both<M> = (<M as Memory>::Block<Front>, <M as Memory>::Block<()>);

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

/// Where the code of the areas is, which is known while a program is compiled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Library {
    /// All parts of all areas are in the program.
    Parts,
    /// Each area is in the program [as one](Area::whole_code), except of the ones with these names: it has nothing of those.
    Whole { except: &'static [&'static str] },
}

impl Library {
    #[doc(hidden)]
    pub const fn has(self, area: &str) -> bool {
        let Self::Whole { except } = self else { return true };
        let mut at = 0;
        while at < except.len() {
            if except[at].len() == area.len() && crate::system::is_name(except[at], area) {
                return false;
            }
            at += 1;
        }
        true
    }

    #[doc(hidden)]
    pub const fn is_whole(self) -> bool {
        matches!(self, Self::Whole { .. })
    }
}
