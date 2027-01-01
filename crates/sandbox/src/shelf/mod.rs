// SPDX-License-Identifier: GPL-3.0-only

//! The mods that are on the card: which there are, what the person allowed each, and which one is open. It is all behind
//! [`Shelf`](oxiflipper_ports::mods::Shelf), so whoever asks knows nothing of this.

mod counter;
mod deed;
mod errand;
mod explain;
mod file;
mod grants;
mod index;
mod keep;
mod look;
mod make;
mod old;
mod ready;
mod record;
mod tally;

use core::{alloc::Layout, future::Future, future::pending, ops::DerefMut, pin::pin};

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_design::Line;
use oxiflipper_kit::{Language, Rights};
use oxiflipper_ports::{
    Card, Clock, Files, Path,
    mods::{Answer, Next, Refusal, Trouble},
};
use oxiflipper_storage::Error;

pub use counter::{Counter, Counters};
pub use errand::{Done, Errand};
pub use explain::Facts;
pub use make::{Listing, Sorter};
pub use ready::Ready;
pub use tally::Tally;

use crate::{
    apart::apart,
    beside::Door,
    cage::Placed,
    files::Home,
    package::{Allowed, load},
};
use counter::{Deed, Question, Wanted};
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

    /// Does this in memory of its own, which is only there meanwhile: the work that is the largest would have room for itself
    /// beside each other one, and beside the mod that is open. None is that there is no memory for it.
    fn within<F: Future>(&self, make: impl FnOnce() -> F) -> impl Future<Output = Option<F::Output>>;

    /// Ends with what [`Listing::make`] says. It is seldom that somebody needs the code for it. None is that there is no
    /// memory for it.
    fn list(&self, listing: Listing<'_>) -> impl Future<Output = Option<Result<u16, Trouble>>>;

    /// The same for [`Errand::perform`], which is each time that a person looks at the list or opens something.
    fn errand(&self, errand: Errand<'_>) -> impl Future<Output = Option<Result<Done, Trouble>>>;

    fn language(&self) -> Language;

    /// In milliseconds, from the clock of the shell.
    fn time(&self) -> u32;

    /// Opens it, and is over when it closed, with what is to open after it. [`Door`] leads to it from when it shows
    /// something. Dropping this ends it.
    fn run(&self, opening: Opening<'_>) -> impl Future<Output = Result<Option<Next>, Trouble>>;

    /// Asks it what is on the card of 13.56 MHz in [`Opening::file`], with [`Guest::explain`](crate::Guest::explain). It
    /// does not open, and nobody sees it.
    fn explain(&self, opening: Opening<'_>, facts: &mut Facts) -> impl Future<Output = Result<(), Trouble>>;
}

/// A mod that the person allowed, and that opens now.
pub struct Opening<'a> {
    card: &'a dyn Card,
    ready: &'a Ready,
    file: Option<&'a str>,
}

impl<'a> Opening<'a> {
    /// The folder of its files, which says which one it is.
    pub fn folder(&self) -> &'a str {
        self.ready.folder.as_str()
    }

    /// What the person allowed, from which its key is made.
    pub fn allowed(&self) -> Allowed {
        self.ready.allowed
    }

    /// What the person opened it with, from `/ext` on.
    pub fn file(&self) -> Option<&'a str> {
        self.file
    }

    /// What it takes while it is open.
    pub fn memory(&self) -> Layout {
        self.ready.memory
    }

    /// Which one it is, for the log.
    pub fn id(&self) -> &'a str {
        self.ready.id.as_str()
    }

    /// What the person allowed it.
    pub fn rights(&self) -> Rights {
        self.allowed().rights()
    }

    /// Puts it in memory, of which this is all and `base` the address.
    pub async fn load(&self, into: &mut [u8], base: u32) -> Result<Placed, Trouble> {
        let path = path(self.ready.path.as_str()).map_err(file::trouble)?;
        let mut file = file::Reader::open(self.card, path).await.map_err(file::trouble)?;
        load(&mut file, &self.ready.allowed, into, base).await.map_err(file::refused)
    }

    /// Its files, those that came with it, and the rest of the card as far as the person allowed it.
    pub fn home(&self) -> Result<Home<'a>, Trouble> {
        let home = Home::new(Files::new(self.card), self.folder(), self.rights(), self.file);
        let home = home.and_then(|home| match &self.ready.shelf {
            Some(shelf) => home.with_shipped(self.ready.path.as_str(), shelf.clone()),
            None => Some(home),
        });
        home.ok_or(Trouble::Refused(Refusal::Damaged))
    }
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
    /// How the last one ended while nobody waited for it. Whoever asks for the same one, with the same file, hears
    /// this, and does not open it again.
    ended: Option<(Wanted, Result<Option<Next>, Trouble>)>,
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
        Self { counters, card, clock, grants: Grants::new(tally), machine, index: Index::new(), ended: None }
    }

    /// Answers until nobody asks any more. Whoever has the memory makes it when [`Counters::wanted`] says so.
    pub async fn serve(&mut self) {
        let mut waits = None;
        while let Some((counter, question)) = waits.take().or_else(|| self.counters.question()) {
            if matches!(question, Question::Open(_)) {
                waits = apart(|| self.open(counter, question)).await;
                continue;
            }
            self.ended = None;
            if matches!(question, Question::Folders | Question::List { is_first: true }) {
                self.index.look_again();
            }
            // These are done or not done, so they do not stop in the middle.
            let ends = matches!(question, Question::Deed(Deed::Install { .. } | Deed::Delete { .. }));
            let given_up = async {
                match ends {
                    true => pending().await,
                    false => counter.given_up().await,
                }
            };
            let answer = match select(apart(|| self.answer(counter, &question)), given_up).await {
                Either::First(answer) => answer,
                Either::Second(()) => Err(Trouble::Failed),
            };
            counter.finish(answer);
        }
    }

    async fn answer(&mut self, counter: &Counter, question: &Question) -> Result<Answer, Trouble> {
        // No script waits here. Whoever runs them has their end.
        if let Question::Explain { file, .. } = question {
            return self.explain(counter, question, file).await;
        }
        match self.look_up(counter, question, 0).await? {
            Done::Answer(answer) => Ok(answer),
            Done::Ready(_) | Done::Unlisted(_) => Err(Trouble::Failed),
        }
    }

    /// Never ends with [`Done::Unlisted`].
    async fn look_up(&mut self, counter: &Counter, question: &Question, from: u16) -> Result<Done, Trouble> {
        loop {
            let errand = Errand {
                card: self.card,
                clock: self.clock,
                grants: &self.grants,
                index: &mut self.index,
                counter,
                is_front: self.counters.is_front(counter),
                language: self.machine.language(),
                question,
                from,
            };
            match self.machine.errand(errand).await.unwrap_or(Err(Trouble::Failed))? {
                Done::Unlisted(digest) => self.make_list(&digest).await?,
                done => return Ok(done),
            }
        }
    }

    async fn make_list(&mut self, digest: &[u8; 32]) -> Result<(), Trouble> {
        let Self { card, machine, index, .. } = self;
        let mut sorter = machine.room().ok_or(Trouble::Failed)?;
        let listing = Listing { card: *card, language: machine.language(), sorter: &mut sorter, digest };
        index.is_new(machine.list(listing).await.unwrap_or(Err(Trouble::Failed))?);
        Ok(())
    }

    /// Gives the question that comes next, when the mod had to close for it.
    async fn open(&mut self, counter: &'a Counter, question: Question) -> Option<(&'a Counter, Question)> {
        let Question::Open(wanted) = &question else { return None };
        if let Some((_, end)) = self.ended.take_if(|(ended, _)| ended == wanted) {
            counter.finish(answer(end));
            return None;
        }
        self.ended = None;
        let machine = self.machine.clone();
        let ready = match select(apart(|| self.look_up(counter, &question, 0)), counter.given_up()).await {
            Either::First(Ok(Done::Ready(ready))) => ready,
            Either::First(Err(trouble)) => {
                counter.finish(Err(trouble));
                return None;
            }
            Either::First(Ok(_)) | Either::Second(()) => {
                counter.finish(Err(Trouble::Failed));
                return None;
            }
        };
        let file = wanted.file.as_ref().map(Line::as_str);
        let opening = Opening { card: self.card, ready: &ready, file };
        let mut running = pin!(machine.within(|| machine.run(opening)));
        let mut waits = Some(counter);
        let mut next = None;
        loop {
            let has_gone = async {
                match waits {
                    Some(counter) => counter.given_up().await,
                    None => pending().await,
                }
            };
            match select3(running.as_mut(), self.counters.next(), has_gone).await {
                Either3::First(end) => {
                    let end = end.unwrap_or(Err(Trouble::Refused(Refusal::TooBig)));
                    match waits {
                        Some(counter) => counter.finish(answer(end)),
                        None if next.is_none() => self.ended = Some((wanted.clone(), end)),
                        None => {}
                    }
                    // It may have changed what is on the card.
                    self.index.look_again();
                    return next;
                }
                Either3::Second((asker, question)) => match question {
                    Question::Open(other) if other == *wanted && waits.is_none() && next.is_none() => {
                        waits = Some(asker)
                    }
                    question if self.counters.is_front(asker) => {
                        machine.with(|visit| visit.close(machine.time()));
                        next = Some((asker, question));
                    }
                    _ => asker.finish(Err(Trouble::Busy)),
                },
                Either3::Third(()) => {
                    if let Some(counter) = waits.take() {
                        counter.finish(Err(Trouble::Failed));
                    }
                    let is_open = machine.with(|visit| {
                        visit.cover();
                        visit.is_open()
                    });
                    if is_open != Some(true) {
                        return next;
                    }
                }
            }
        }
    }
}

fn answer(end: Result<Option<Next>, Trouble>) -> Result<Answer, Trouble> {
    end.map(|next| next.map_or(Answer::Done, Answer::Next))
}
