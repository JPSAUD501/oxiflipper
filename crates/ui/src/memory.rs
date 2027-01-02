// SPDX-License-Identifier: GPL-3.0-only

//! What the platform gives to the areas that are open: a place for each, as large as that area says, and its code.

use core::ops::{Deref, DerefMut};

use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_stays::Stays;

use crate::{
    area::Area,
    beside::{Lasted, Lasting},
    cases::{Block, Cases, Shape},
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
    /// A work, as whoever does the works of these areas gets it. Its clones are the same one.
    type Work<R: Registry>: Clone + 'static;
    /// What a work found, as they give it.
    type Found<R: Registry>: 'static;
    /// What the works of an area keep, as they have it.
    type Held<R: Registry>: 'static;

    type Path: KeptPath;

    const LIBRARY: Library;

    /// There is one place for it, because one disk is lent at a time.
    fn keep_path(&mut self, path: &Line) -> Self::Path;

    /// A place as large as this type, with its empty value made in there.
    fn place<T: Stays + Default>(&mut self) -> Result<Self::Place<T>, NotHere>;

    /// The place of what the shell has for as long as the device is on. It is asked for as that starts, before all others,
    /// and there is no other answer.
    fn first<T: Stays + Default>(&mut self) -> Self::Place<T>;

    /// Memory of this shape, with no value in there yet.
    fn block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Result<Self::Block<H>, NotHere>;

    /// The same for the first screen of the device, as [`Memory::first`].
    fn first_block<H: Stays + Default>(&mut self, shape: &'static Shape) -> Self::Block<H>;

    /// A work that this part wants, for whoever does it. There is none when it has no room.
    fn work<R: Registry>(&mut self, part: PartId, wanted: Wanted<'_, Self::Cases, Self::Path>)
    -> Option<Self::Work<R>>;

    fn see<R: Registry>(found: &Self::Found<R>) -> Found<'_, Self::Cases>;
    /// Gives it to whoever may keep it. What [lasts](Found::Lasts) is only to be seen.
    fn open<R: Registry>(found: Self::Found<R>, to: &mut dyn FnMut(<Self::Cases as Cases>::Lent<'_>));

    /// It is given back when it is not of the area on this line.
    fn lend<R: Registry>(block: Self::Block<()>, area: u8) -> Result<Self::Held<R>, Self::Block<()>>;
    fn take_back<R: Registry>(held: Self::Held<R>) -> Self::Block<()>;

    /// To ask again for what is on its way changes nothing. What came is kept at least until something else is asked for.
    /// `area` is its name, and `gate` is the code itself, when it is in the program.
    fn code(
        &mut self,
        area: &'static str,
        part: PartId,
        gate: Option<&'static dyn Gate<Self::Cases>>,
    ) -> Result<Self::Code, NotHere>;

    /// The code of the first screen, or of a [part that stays](crate::Area::RESIDENT), which never goes.
    fn always(gate: &'static dyn Gate<Self::Cases>) -> Self::Code;

    /// Somebody else needs the memory now, so what is only kept for the next time goes.
    fn forgets(&mut self) {}

    /// Puts what an area knows, and what its works keep, on the card as it is, byte for byte. [`Stays`] allows for that, for
    /// as long as this firmware runs. It gives both back when it cannot. Whoever wants the room before all of it is written
    /// waits.
    fn put_away(&mut self, room: Self::Block<Front>, held: Self::Block<()>) -> Result<Self::Away, Both<Self>>;

    /// What cannot come now stays where it is, so nothing is lost while the card is out.
    fn bring_back(&mut self, away: Self::Away) -> Result<Both<Self>, (Self::Away, NotHere)>;
}

/// Memory that gives what the works of an area keep with its type, as on a computer.
pub trait Typed: Memory {
    /// It is given back when it is of another area.
    fn held<A: Area>(block: Self::Block<()>) -> Result<Self::Place<A::Held>, Self::Block<()>>;
    fn block_of<A: Area>(held: Self::Place<A::Held>) -> Self::Block<()>;
}

/// Where the path of the disk is that the person lends.
pub trait KeptPath: Clone + 'static {
    /// None when another disk was lent since.
    fn read(&self) -> Option<Line>;
}

/// Where there is room, it goes along itself.
impl KeptPath for Line {
    fn read(&self) -> Option<Line> {
        Some(self.clone())
    }
}

/// What somebody wants done.
pub enum Wanted<'a, C: Cases, P> {
    Lasts(Lasting<P>),
    Work(C::Seen<'a>),
}

/// What there is to see of a find.
pub enum Found<'a, C: Cases> {
    Lasts(Lasted),
    Of(C::Seen<'a>),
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
