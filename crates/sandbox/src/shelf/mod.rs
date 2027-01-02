// SPDX-License-Identifier: GPL-3.0-only

//! The mods that are on the card: which there are, what the person allowed each, and which one is open. It is all behind
//! [`Shelf`](oxiflipper_ports::mods::Shelf), so whoever asks knows nothing of this.

mod counter;
mod deed;
mod errand;
mod file;
mod grants;
mod index;
mod keep;
mod load;
mod look;
mod make;
mod old;
mod opening;
mod ready;
mod record;
mod tally;

use core::{
    cell::Cell,
    future::{Future, poll_fn},
    ops::DerefMut,
    pin::pin,
    task::{Context, Poll},
};

use oxiflipper_kit::Language;
use oxiflipper_ports::{
    Card, Clock, Path, Stop,
    mods::{Answer, Next, Trouble},
};
use oxiflipper_storage::Error;

pub use counter::{Asked, Counter, Counters, Table};
pub use errand::{Done, Errand, Job};
pub use make::{Listing, Sorter};
pub use opening::Opening;
pub use ready::Ready;
pub use tally::Tally;

use crate::beside::Door;
use counter::{Question, Wanted, What};
use grants::Grants;
use index::Index;

const APPS: &str = "/ext/apps";
const DATA: &str = "/ext/apps_data";
/// What the device keeps on the card about the mods.
const OWN: &str = "/ext/.mods";

fn path(path: &str) -> Result<Path<'_>, Error> {
    Path::named(path)
}

/// What opens a mod. The firmware has the one of the chip.
pub trait Machine: Door + Clone {
    type Room<'a>: DerefMut<Target = Sorter>
    where
        Self: 'a;

    /// Memory to put the list in order, while no mod is open. It is [`Sorter::EMPTY`]. None is that something else has it.
    fn room(&self) -> Option<Self::Room<'_>>;

    /// Ends with what [`Job::perform`] says, which is each time that a person looks at the list or opens something. None is
    /// that there is no memory for it.
    fn errand(&self, job: Job<'_>) -> impl Future<Output = Option<Result<Done, Trouble>>>;

    fn language(&self) -> Language;

    /// In milliseconds, from the clock of the shell.
    fn time(&self) -> u32;

    /// Opens it, and is over when it closed, with what is to open after it. [`Door`] leads to it from when it shows
    /// something. Dropping this ends it. One that only [explains](Opening::explains) something does not open.
    fn run(&self, opening: &Opening<'_>) -> impl Future<Output = Result<Option<Next>, Trouble>>;
}

/// Answers all who ask for mods, one question after the other, and has the one that is open.
///
/// While one is open it has the memory and the card. A program that asks for anything then hears that it is busy. When the
/// screen asks for something else, the person is somewhere else, and the mod closes first. It does not close because
/// nobody waits for its end any more: the person went on to another area, finds it when they come back, and can close it
/// from the quick panel.
pub struct Keeper<'a, M> {
    counters: &'a Counters,
    card: &'a dyn Card,
    clock: &'a dyn Clock,
    grants: Grants<'a>,
    machine: M,
    index: Index,
    /// The one that opened last.
    last: Wanted,
    /// How it ended while nobody waited for it. Whoever asks for the same one, with the same file, hears this, and does not
    /// open it again.
    ended: Option<Result<Option<Next>, Trouble>>,
}

/// Who waits while a mod is open.
struct Waits<'a> {
    counter: Option<&'a Counter>,
    /// Somebody else has the screen now, with this question.
    next: Option<&'a Counter>,
}

impl<'a, M: Machine> Keeper<'a, M> {
    /// `card` is the desk of the mods and of what is open, and nobody else's.
    pub const fn new(
        counters: &'a Counters,
        card: &'a dyn Card,
        clock: &'a dyn Clock,
        tally: Tally<'a>,
        machine: M,
    ) -> Self {
        let (grants, index, last) = (Grants::new(tally), Index::new(), Wanted::NOTHING);
        Self { counters, card, clock, grants, machine, index, last, ended: None }
    }

    /// Answers until nobody asks any more. Whoever has the memory makes it when [`Counters::wanted`] says so.
    pub async fn serve(&mut self) {
        let mut next = None;
        while let Some(counter) = next.take().or_else(|| self.counters.next()) {
            let mut waits = Waits { counter: Some(counter), next: None };
            let end = match self.known(counter) {
                Some(ended) => Some(ended),
                None => self.answer(counter, &mut waits).await,
            };
            next = waits.next;
            match (waits.counter, end) {
                (Some(counter), Some(end)) => {
                    if let Ok(Some(next)) = &end {
                        counter.tell(Answer::Next(next.clone()));
                    }
                    counter.finish(end.map(drop));
                }
                (None, end) if next.is_none() => self.ended = end,
                _ => {}
            }
        }
    }

    /// The end of the mod that it asks for, when nobody heard it yet.
    fn known(&mut self, counter: &Counter) -> Option<Result<Option<Next>, Trouble>> {
        let ended = self.ended.take();
        let question = counter.question()?;
        let Question { what, wanted } = &*question;
        match what {
            What::Open if *wanted == self.last => return ended,
            What::Folders | What::List { is_first: true } => self.index.look_again(),
            _ => {}
        }
        None
    }

    /// None is that whoever asked went away before anything came of it.
    async fn answer(&mut self, counter: &'a Counter, waits: &mut Waits<'a>) -> Option<Result<Option<Next>, Trouble>> {
        let never = Stop::new();
        let (ends, explains) = match counter.question()?.what {
            // These are done or not done, so they do not stop in the middle.
            What::Install { .. } | What::Delete(_) => (true, false),
            ref what => (false, matches!(what, What::Explain(_))),
        };
        let stop = if ends { &never } else { counter.gone() };
        let (mut from, mut ready) = (0, None);
        loop {
            match stop.race(|| self.look_up(counter, from, &mut ready)).await.unwrap_or(Err(Trouble::Failed)) {
                Ok(Done::Ready) => {}
                end => return Some(end.map(|_| None)),
            }
            let Some(ready) = &ready else { return Some(Err(Trouble::Failed)) };
            self.last = counter.question()?.wanted.clone();
            // It may change what is on the card.
            self.index.look_again();
            let (asks, has_told) = (explains.then_some(counter), Cell::new(false));
            let opening = Opening { card: self.card, ready, file: self.last.file(), asks, has_told };
            let mut running = pin!(self.machine.run(&opening));
            let end = poll_fn(|cx| match running.as_mut().poll(cx) {
                Poll::Ready(end) => Poll::Ready(Some(end)),
                Poll::Pending if self.look_around(cx, explains, waits) => Poll::Ready(None),
                Poll::Pending => Poll::Pending,
            });
            match end.await? {
                // Another one may know it.
                Ok(_) if explains && !opening.has_told.get() => {}
                Err(trouble) if explains && trouble != Trouble::NoCard => {}
                end => return Some(end),
            }
            from = ready.at + 1;
        }
    }

    /// Hears who asks while a mod is open, and who went away. It says whether nobody can have that mod any more.
    fn look_around(&self, cx: &Context<'_>, explains: bool, waits: &mut Waits<'a>) -> bool {
        self.counters.register(cx);
        if let Some(counter) = waits.counter.take_if(|counter| counter.gone().is_stopped()) {
            counter.finish(Err(Trouble::Failed));
            let is_open = self.machine.with(|visit| {
                visit.cover();
                visit.is_open()
            });
            if is_open != Some(true) {
                return true;
            }
        }
        while !explains && let Some(asker) = self.counters.next() {
            let is_same = asker.question().is_some_and(
                |question| matches!(&*question, Question { what: What::Open, wanted } if *wanted == self.last),
            );
            if is_same && waits.counter.is_none() && waits.next.is_none() {
                waits.counter = Some(asker);
            } else if self.counters.is_front(asker) {
                self.machine.with(|visit| visit.close(self.machine.time()));
                waits.next = Some(asker);
            } else {
                asker.finish(Err(Trouble::Busy));
            }
        }
        false
    }

    async fn look_up(&mut self, counter: &Counter, from: u16, ready: &mut Option<Ready>) -> Result<Done, Trouble> {
        loop {
            let errand = Errand {
                card: self.card,
                clock: self.clock,
                grants: &self.grants,
                index: &mut self.index,
                counter,
                is_front: self.counters.is_front(counter),
                language: self.machine.language(),
                from,
                ready,
            };
            let digest = match perform(&self.machine, Job::Errand(errand)).await? {
                Done::Unlisted(digest) => digest,
                done => return Ok(done),
            };
            let mut sorter = self.machine.room().ok_or(Trouble::NoRoom)?;
            let language = self.machine.language();
            let listing = Listing { card: self.card, language, sorter: &mut sorter, digest: &digest };
            let Done::Listed(count) = perform(&self.machine, Job::List(listing)).await? else {
                return Err(Trouble::Failed);
            };
            self.index.is_new(count);
        }
    }
}

async fn perform(machine: &impl Machine, job: Job<'_>) -> Result<Done, Trouble> {
    machine.errand(job).await.unwrap_or(Err(Trouble::NoRoom))
}
