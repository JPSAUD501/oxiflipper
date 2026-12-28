// SPDX-License-Identifier: GPL-3.0-only

//! What the shell knows of a work, while the work itself stays with the area that wants it.

use oxiflipper_app::Needs;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_stays::Stays;

use crate::{
    beside::Lasting,
    gate::{About, KNOWN, Like, Slot},
    memory::PartId,
    work::Work,
};

/// A work of one of the areas, by its number. Whoever keeps it has nothing of the area, so it is as small for a script as
/// for one key, and the area can go.
///
/// Two that are equal are the same work with the same value. One [becomes](Work::becomes) the other when they have the
/// same number, and the room of the area gives those out: see [`System::work_of`](crate::System::work_of).
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Ticket {
    /// The part that wants it, and whose code does it.
    pub part: PartId,
    number: u32,
    version: u32,
    about: About,
}

impl Ticket {
    pub(crate) const fn new(part: PartId, (number, version): Mark, about: About) -> Self {
        Self { part, number, version, about }
    }

    pub(crate) const fn is_of(&self, (number, _): Mark) -> bool {
        self.number == number
    }
}

impl Work for Ticket {
    fn effect(&self) -> Effect {
        self.about.effect
    }

    fn name(&self) -> &str {
        self.about.name.as_str()
    }

    fn needs(&self) -> Needs {
        self.about.needs
    }

    fn becomes(&self, next: &Self) -> bool {
        self.part.area == next.part.area && self.number == next.number
    }

    fn has_one_yes(&self) -> bool {
        self.about.has_one_yes
    }
}

/// The number of a work, and that of its value.
pub(crate) type Mark = (u32, u32);

/// What a work is when it goes on beside the screen, where nothing but the one that began is kept: any other value is the
/// next one.
pub(crate) const fn mark_beside((number, version): Mark, like: Like) -> Mark {
    match like {
        Like::Same => (number, version),
        Like::Becomes => (number, version + 1),
        Like::Other => (number + 1, 0),
    }
}

/// When none began before.
pub(crate) const FIRST: Mark = (1, 0);

/// One that [lasts](crate::Beside::lasts), for as long as it goes on.
pub(crate) struct Kept {
    pub mark: Mark,
    /// The line of the area that has it.
    pub area: u8,
    pub what: Lasting,
}

impl Kept {
    /// See [`mark_beside`].
    pub fn mark_of(begun: Option<&Self>, what: &Lasting) -> Mark {
        begun.map_or(FIRST, |kept| mark_beside(kept.mark, kept.what.like(what)))
    }
}

/// The marks of the works that a room keeps, one for each [`Slot`].
#[derive(Default, Stays)]
pub(crate) struct Marks([Option<Mark>; Slot::COUNT as usize]);

impl Marks {
    pub const fn of(&self, slot: Slot) -> Option<Mark> {
        self.0[slot as usize]
    }

    pub const fn set(&mut self, slot: Slot, mark: Option<Mark>) {
        self.0[slot as usize] = mark;
    }

    /// The screen may want something else now. `likes` is how each of [`KNOWN`] is to that, and `last` is the last number
    /// that anything got.
    pub fn renew(&mut self, likes: Option<[Like; KNOWN.len()]>, last: &mut u32) {
        let mark = likes.map(|likes| {
            let known = || KNOWN.into_iter().zip(likes).filter_map(|(slot, like)| Some((self.of(slot)?, like)));
            let is = |wanted: Like| known().find(|(_, like)| *like == wanted).map(|(mark, _)| mark);
            is(Like::Same).unwrap_or_else(|| {
                *last += 1;
                // A permit goes along with the number, so all that have it have to become this.
                let is_whole =
                    |number: &u32| known().filter(|((of, _), _)| of == number).all(|(_, like)| like == Like::Becomes);
                let number = is(Like::Becomes).map(|(number, _)| number).filter(is_whole);
                (number.unwrap_or(*last), *last)
            })
        });
        self.set(Slot::Now, mark);
    }

    /// Which one this is given out from, to whoever does it.
    pub fn gives(&self, ticket: &Ticket) -> Option<Slot> {
        let is_it = |slot: &Slot| self.of(*slot).is_some_and(|mark| ticket.is_of(mark) && mark.1 == ticket.version);
        [Slot::Now, Slot::Asked].into_iter().find(is_it)
    }

    /// Whether this is the one that was given last.
    pub fn has_begun(&self, ticket: &Ticket) -> bool {
        self.of(Slot::Begun).is_some_and(|mark| ticket.is_of(mark))
    }
}
