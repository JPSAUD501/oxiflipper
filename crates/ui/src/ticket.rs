// SPDX-License-Identifier: GPL-3.0-only

//! What the shell knows of a work, while the work itself stays with the area that wants it.

use oxiflipper_app::Needs;
use oxiflipper_design::Text;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_stays::Stays;

use crate::{beside::Beside, memory::PartId, work::Work};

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
    effect: Effect,
    name: Text<32>,
    needs: Needs,
    has_one_yes: bool,
}

impl Ticket {
    pub(crate) fn new<W: Work>(part: PartId, (number, version): Mark, work: &W) -> Self {
        Self {
            part,
            number,
            version,
            effect: work.effect(),
            name: Text::of(work.name()),
            needs: work.needs(),
            has_one_yes: work.has_one_yes(),
        }
    }

    pub(crate) const fn is_of(&self, (number, _): Mark) -> bool {
        self.number == number
    }
}

impl Work for Ticket {
    fn effect(&self) -> Effect {
        self.effect
    }

    fn name(&self) -> &str {
        self.name.as_str()
    }

    fn needs(&self) -> Needs {
        self.needs
    }

    fn becomes(&self, next: &Self) -> bool {
        self.part.area == next.part.area && self.number == next.number
    }

    fn has_one_yes(&self) -> bool {
        self.has_one_yes
    }
}

/// The number of a work, and that of its value.
pub(crate) type Mark = (u32, u32);

#[derive(Clone, Stays)]
pub(crate) struct Kept<W> {
    pub mark: Mark,
    pub work: W,
}

impl<W: Work> Kept<W> {
    /// What this work is when it goes on beside the screen, where nothing but the one that began is kept: any other value
    /// is the next one.
    pub fn beside(begun: Option<&Self>, work: &W) -> Mark {
        match begun {
            None => (1, 0),
            Some(begun) if begun.work == *work => begun.mark,
            Some(Self { mark: (number, version), work: before }) if before.becomes(work) => (*number, version + 1),
            Some(Self { mark: (number, _), .. }) => (number + 1, 0),
        }
    }
}

/// The works of one area that somebody has a [`Ticket`] of.
#[derive(Stays)]
pub(crate) struct Works<W> {
    /// What its screen wants.
    now: Option<Kept<W>>,
    /// What a key began, and nobody took yet.
    asked: Option<Kept<W>>,
    /// What was given last to whoever does it.
    begun: Option<Kept<W>>,
    beside: [Option<Kept<W>>; 2],
}

impl<W> Default for Works<W> {
    fn default() -> Self {
        Self { now: None, asked: None, begun: None, beside: [None, None] }
    }
}

impl<W: Work> Works<W> {
    /// The screen may want something else now. `last` is the last number that anything got.
    pub fn renew(&mut self, work: Option<W>, last: &mut u32) {
        let Some(work) = work else {
            self.now = None;
            return;
        };
        let known = || [&self.begun, &self.asked, &self.now].into_iter().flatten();
        let mark = known().find(|kept| kept.work == work).map_or_else(
            || {
                *last += 1;
                let becomes = |kept: &&Kept<W>| kept.work.becomes(&work);
                // A permit goes along with the number, so all that have it have to become this.
                let is_whole = |number: &u32| known().filter(|kept| kept.mark.0 == *number).all(|kept| becomes(&kept));
                let number = known().find(becomes).map(|kept| kept.mark.0).filter(is_whole);
                (number.unwrap_or(*last), *last)
            },
            |kept| kept.mark,
        );
        self.now = Some(Kept { mark, work });
    }

    pub fn now(&self) -> Option<&Kept<W>> {
        self.now.as_ref()
    }

    pub fn keeps(&mut self) {
        self.asked.clone_from(&self.now);
    }

    /// This one is given to whoever does it, or goes on with this value.
    pub fn begins(&mut self, ticket: &Ticket) -> Option<&W> {
        let is_it = |kept: &&Kept<W>| ticket.is_of(kept.mark) && kept.mark.1 == ticket.version;
        self.begun = [&self.now, &self.asked].into_iter().flatten().find(is_it).cloned();
        debug_assert!(self.begun.is_some(), "{} is of no screen", ticket.name());
        self.begun.as_ref().map(|kept| &kept.work)
    }

    pub fn begun(&self, ticket: &Ticket) -> Option<&W> {
        self.begun.as_ref().filter(|kept| ticket.is_of(kept.mark)).map(|kept| &kept.work)
    }

    pub fn beside(&self, beside: Beside) -> Option<&Kept<W>> {
        self.beside[place(beside)?].as_ref()
    }

    pub fn begins_beside(&mut self, beside: Beside, work: W) -> Option<&W> {
        let place = place(beside)?;
        let mark = Kept::beside(self.beside[place].as_ref(), &work);
        Some(&self.beside[place].insert(Kept { mark, work }).work)
    }
}

/// Only these are wanted by an open area. The others are of no room. What moves behind the lock is of the first screen
/// alone, which listens to nothing, so no other room pays for a third one.
const fn place(beside: Beside) -> Option<usize> {
    match beside {
        Beside::Listening | Beside::Lock => Some(0),
        Beside::Gps => Some(1),
        Beside::FiveVolts | Beside::Beacon | Beside::Asked => None,
    }
}
