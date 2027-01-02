// SPDX-License-Identifier: GPL-3.0-only

//! What the shell knows of a work, while the work itself stays with the area that wants it.

use oxiflipper_app::Needs;
use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_stays::Stays;

use crate::{
    beside::{Beside, Lasting},
    gate::{About, KNOWN, Like, Slot},
    memory::{KeptPath, PartId},
    options::Number,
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

/// What began of those that [last](Beside::lasts), for as long as it goes on: a place for each, with only what that one
/// has to say. The path of the disk is where `P` says.
pub(crate) struct Lasts<P> {
    five_volts: Option<Kept<()>>,
    beacon: Option<Kept<Beacon>>,
    disk: Option<Kept<(P, bool)>>,
}

type Beacon = (Number<1, 10>, Number<0, 6>);

impl<P> Default for Lasts<P> {
    fn default() -> Self {
        Self { five_volts: None, beacon: None, disk: None }
    }
}

#[derive(Clone, Copy)]
struct Kept<T> {
    mark: Mark,
    /// The line of the area that has it.
    area: u8,
    what: T,
}

impl<P: KeptPath> Lasts<P> {
    /// It, and the line of the area that has it.
    pub fn of(&self, beside: Beside) -> Option<(u8, Lasting)> {
        let Kept { area, what, .. } = self.kept(beside)?;
        Some((area, what.read()?))
    }

    /// The same for who passes it on.
    pub fn given(&self, beside: Beside) -> Option<Lasting<P>> {
        self.kept(beside).map(|kept| kept.what)
    }

    fn kept(&self, beside: Beside) -> Option<Kept<Lasting<P>>> {
        fn with<T, P>(kept: &Option<Kept<T>>, what: impl FnOnce(&T) -> Lasting<P>) -> Option<Kept<Lasting<P>>> {
            kept.as_ref().map(|kept| Kept { mark: kept.mark, area: kept.area, what: what(&kept.what) })
        }
        match beside {
            Beside::FiveVolts => with(&self.five_volts, |()| Lasting::FiveVolts),
            Beside::Beacon => with(&self.beacon, |&(every, strength)| Lasting::Beacon { every, strength }),
            Beside::Disk => with(&self.disk, |(path, is_read_only)| Lasting::Disk {
                path: path.clone(),
                is_read_only: *is_read_only,
            }),
            Beside::Listening | Beside::Gps | Beside::Lock | Beside::Asked => None,
        }
    }

    /// What this is to the one that goes on: see [`mark_beside`].
    pub fn mark_of(&self, beside: Beside, what: &Lasting) -> Mark {
        self.kept(beside).map_or(FIRST, |kept| {
            mark_beside(kept.mark, kept.what.read().map_or(Like::Other, |before| before.like(what)))
        })
    }

    pub fn begins(&mut self, beside: Beside, area: u8, what: &Lasting, keep: impl FnOnce(&Line) -> P) {
        let mark = self.mark_of(beside, what);
        match what.with_path(keep) {
            Lasting::FiveVolts => self.five_volts = Some(Kept { mark, area, what: () }),
            Lasting::Beacon { every, strength } => {
                self.beacon = Some(Kept { mark, area, what: (every, strength) });
            }
            Lasting::Disk { path, is_read_only } => self.disk = Some(Kept { mark, area, what: (path, is_read_only) }),
        }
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
