// SPDX-License-Identifier: GPL-3.0-only

//! The values of an area for whoever does not know the area: the shell, which is there once for all of them, and whose
//! code is not the code of the part that is loaded. Each is what it was in there, and only a label says which it is.

use core::alloc::Layout;

use oxiflipper_stays::Stays;

use crate::{area::Area, gate::Slot};

/// Which of the values of an area something is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    Room,
    Held,
    Options,
    Work,
    Found,
}

/// The type for each [`Kind`].
pub trait Sort: 'static {
    type Of<A: Area>: Stays;
    const KIND: Kind;
}

macro_rules! sorts {
    ($($Name:ident($A:ident): $Of:ty;)*) => {
        $(
            pub enum $Name {}

            impl Sort for $Name {
                type Of<$A: Area> = $Of;
                const KIND: Kind = Kind::$Name;
            }
        )*
    };
}

/// One for each, which only names it.
pub mod sort {
    use super::{Area, Kind, Sort};

    sorts! {
        Room(A): A;
        Held(A): A::Held;
        Options(A): A::Options;
        Work(A): A::Work;
        Found(A): A::Found;
    }
}

/// What a value is, for whoever compares: of which area, which of its values, and how it lies in memory. Two builds of the
/// same sources give the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Label {
    /// Made of the name of the area.
    area: u16,
    kind: Kind,
    align: u8,
    size: u32,
}

impl Label {
    pub const fn of<A: Area, S: Sort>() -> Self {
        const { assert!(align_of::<S::Of<A>>() <= 128) }
        Self {
            area: mark_of(A::CARD.name),
            kind: S::KIND,
            align: align_of::<S::Of<A>>() as u8,
            size: size_of::<S::Of<A>>() as u32,
        }
    }

    /// There is none for a label that nobody made.
    pub fn layout(&self) -> Option<Layout> {
        Layout::from_size_align(self.size as usize, self.align.into()).ok()
    }
}

/// What a [`Label`] has of the name of its area.
pub const fn mark_of(name: &str) -> u16 {
    let (name, mut hash, mut at) = (name.as_bytes(), 0x811c_9dc5_u32, 0);
    while at < name.len() {
        hash = (hash ^ name[at] as u32).wrapping_mul(0x0100_0193);
        at += 1;
    }
    (hash ^ hash >> 16) as u16
}

/// Whether no two of these names make the same mark.
#[doc(hidden)]
pub const fn have_own_marks(cards: &[&crate::Card]) -> bool {
    let mut one = 0;
    while one < cards.len() {
        let mut other = one + 1;
        while other < cards.len() {
            let are_both_there = !cards[one].name.is_empty() && !cards[other].name.is_empty();
            if are_both_there && mark_of(cards[one].name) == mark_of(cards[other].name) {
                return false;
            }
            other += 1;
        }
        one += 1;
    }
    true
}

/// What a block has room for: a value that is there once, and behind it so many of another kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shape {
    pub first: Label,
    pub each: Label,
    pub count: u8,
}

impl Shape {
    /// Of what an open area knows, with a place for a work in each [`Slot`] that it ever uses.
    pub const fn room<A: Area>() -> Self {
        Self { first: Label::of::<A, sort::Room>(), each: Label::of::<A, sort::Work>(), count: Slot::count(A::BESIDE) }
    }

    /// Of what its works keep.
    pub const fn held<A: Area>() -> Self {
        let held = Label::of::<A, sort::Held>();
        Self { first: held, each: held, count: 0 }
    }
}

/// All that is made for one area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shapes {
    pub room: Shape,
    pub held: Shape,
    /// Of a job: its work, and what that found and nobody took yet.
    pub job: Shape,
}

impl Shapes {
    /// The most things that a job found and that wait for the screen to look. The job waits when there are more.
    pub const FACTS: usize = 4;
    /// Large ones have fewer places, in so many bytes. With two, a job goes on while the screen looks at what it found last.
    const BYTES_OF_FACTS: usize = 640;

    #[doc(hidden)]
    pub const fn of<A: Area>() -> Self {
        let mut count = Self::FACTS;
        while count > 2 && count * size_of::<A::Found>() > Self::BYTES_OF_FACTS {
            count -= 1;
        }
        let job =
            Shape { first: Label::of::<A, sort::Work>(), each: Label::of::<A, sort::Found>(), count: count as u8 };
        Self { room: Shape::room::<A>(), held: Shape::held::<A>(), job }
    }
}

/// How the values go from one side to the other. The device compares a [`Label`], and a computer knows the types.
///
/// Nothing that these take back is a panic: whoever gets a value of something else has none.
pub trait Cases: 'static {
    /// A value to look at.
    type Seen<'a>: Copy;
    /// A value to change, or a place for one.
    type Lent<'a>;

    fn see<A: Area, S: Sort>(value: &S::Of<A>) -> Self::Seen<'_>;
    fn look<A: Area, S: Sort>(seen: Self::Seen<'_>) -> Option<&S::Of<A>>;

    fn lend<A: Area, S: Sort>(value: &mut S::Of<A>) -> Self::Lent<'_>;
    fn open<A: Area, S: Sort>(lent: Self::Lent<'_>) -> Option<&mut S::Of<A>>;

    /// Puts the first value in a place for it. It is made there, because some take kilobytes.
    fn begin<A: Area, S: Sort>(place: Self::Lent<'_>)
    where
        S::Of<A>: Default;

    /// Takes a value out for good, and nobody asks for it again.
    fn take<A: Area, S: Sort>(parcel: Self::Lent<'_>) -> Option<S::Of<A>>;

    /// Gives a value to somebody who may [keep](Row::keep) it.
    fn give<A: Area, S: Sort>(value: S::Of<A>, to: &mut dyn FnMut(Self::Lent<'_>));

    /// What somebody has been lent, to look at.
    fn peek<'a>(lent: &'a Self::Lent<'_>) -> Self::Seen<'a>;
}

/// The three things that are in a [`Block`], each for itself.
pub struct Opened<'a, H, C: Cases, R> {
    pub front: &'a mut H,
    pub first: C::Lent<'a>,
    pub row: R,
}

/// Memory of a [`Shape`]. The code of the area puts the first value in there. In front of it is an `H`, which is of whoever
/// has this.
pub trait Block<H: 'static, C: Cases> {
    type Row<'a>: Row<C>
    where
        Self: 'a;

    fn front(&self) -> &H;
    fn first(&self) -> C::Seen<'_>;
    /// None when nothing is there.
    fn one(&self, at: usize) -> Option<C::Seen<'_>>;
    fn open(&mut self) -> Opened<'_, H, C, Self::Row<'_>>;
}

/// The values behind the first one in a [`Block`]. Each can be there or not. They are plain bytes for whoever has them, so
/// nobody has to know what they are to keep one.
pub trait Row<C: Cases> {
    /// None when nothing is there.
    fn one(&self, at: usize) -> Option<C::Seen<'_>>;
    fn keep(&mut self, at: usize, value: C::Lent<'_>);
    /// It is there twice then, or in none of both places.
    fn copy(&mut self, from: usize, to: usize);
    fn empty(&mut self, at: usize);
}

/// Does something with a value whose type only the registry knows.
pub trait Packs {
    type Packed;
    fn pack<A: Area, S: Sort>(self, value: S::Of<A>) -> Self::Packed;
}

/// One value of one of all the areas.
pub trait OfAll {
    fn pack<P: Packs>(self, packs: P) -> P::Packed;
}
