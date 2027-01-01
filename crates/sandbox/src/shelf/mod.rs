// SPDX-License-Identifier: GPL-3.0-only

//! The mods that are on the card: which there are, what the person allowed each, and which one is open. It is all behind
//! [`Shelf`](oxiflipper_ports::mods::Shelf), so whoever asks knows nothing of this.

mod counter;
mod explain;
mod file;
mod grants;
mod index;
mod old;
mod record;
mod tally;
mod work;

use core::{alloc::Layout, future::Future, future::pending, ops::DerefMut, pin::pin};

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_design::Line;
use oxiflipper_kit::{Language, Rights};
use oxiflipper_ports::{
    Card, Clock, Files, Path,
    mods::{Answer, Key, Next, Refusal, Trouble},
};
use oxiflipper_storage::Error;

pub use counter::{Counter, Counters};
pub use explain::Facts;
pub use index::Sorter;
pub use tally::Tally;

use crate::{
    apart::apart,
    beside::Door,
    cage::Placed,
    files::Home,
    package::{Allowed, Package, load},
    shipped,
};
use counter::{Question, Wanted};
use grants::{Grants, HomeName};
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
    id: &'a str,
    path: &'a str,
    file: Option<&'a str>,
    folder: &'a HomeName,
    allowed: Allowed,
    memory: Layout,
    shelf: Option<&'a shipped::Shelf>,
}

impl<'a> Opening<'a> {
    /// The folder of its files, which says which one it is.
    pub fn folder(&self) -> &'a str {
        self.folder.as_str()
    }

    /// What the person allowed, from which its key is made.
    pub fn allowed(&self) -> Allowed {
        self.allowed
    }

    /// What the person opened it with, from `/ext` on.
    pub fn file(&self) -> Option<&'a str> {
        self.file
    }

    /// What it takes while it is open.
    pub fn memory(&self) -> Layout {
        self.memory
    }

    /// Which one it is, for the log.
    pub fn id(&self) -> &'a str {
        self.id
    }

    /// What the person allowed it.
    pub fn rights(&self) -> Rights {
        self.allowed.rights()
    }

    /// Puts it in memory, of which this is all and `base` the address.
    pub async fn load(&self, into: &mut [u8], base: u32) -> Result<Placed, Trouble> {
        let path = path(self.path).map_err(file::trouble)?;
        let mut file = file::Reader::open(self.card, path).await.map_err(file::trouble)?;
        load(&mut file, &self.allowed, into, base).await.map_err(file::refused)
    }

    /// Its files, those that came with it, and the rest of the card as far as the person allowed it.
    pub fn home(&self) -> Result<Home<'a>, Trouble> {
        let home = Home::new(Files::new(self.card), self.folder.as_str(), self.allowed.rights(), self.file);
        let home = home.and_then(|home| match self.shelf {
            Some(shelf) => home.with_shipped(self.path, shelf.clone()),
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

/// What is read of a mod before it opens.
struct Prepared {
    path: Line,
    folder: HomeName,
    allowed: Allowed,
    memory: Layout,
    shelf: Option<shipped::Shelf>,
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
        let machine = self.machine.clone();
        let mut waits = None;
        while let Some((counter, question)) = waits.take().or_else(|| self.counters.question()) {
            if let Question::Open(wanted) = question {
                waits = apart(|| self.open(counter, wanted)).await;
                continue;
            }
            self.ended = None;
            let answer = match question {
                // These are done or not done, so they do not stop in the middle.
                Question::Install { from, folder, is_unsigned } => {
                    let work = machine.within(|| self.install(counter, from.as_str(), folder.as_str(), is_unsigned));
                    work.await.unwrap_or(Err(Trouble::Failed)).map(Answer::Installed)
                }
                Question::Delete { key, how } => {
                    let work = machine.within(|| self.delete(counter, &key, how));
                    work.await.unwrap_or(Err(Trouble::Failed)).map(Answer::Trashed)
                }
                question => match select(machine.within(|| self.answer(counter, question)), counter.given_up()).await {
                    Either::First(Some(answer)) => answer,
                    Either::First(None) | Either::Second(()) => Err(Trouble::Failed),
                },
            };
            counter.finish(answer);
        }
    }

    /// Gives the question that comes next, when the mod had to close for it.
    async fn open(&mut self, counter: &'a Counter, wanted: Wanted) -> Option<(&'a Counter, Question)> {
        if let Some((_, end)) = self.ended.take_if(|(ended, _)| *ended == wanted) {
            counter.finish(answer(end));
            return None;
        }
        self.ended = None;
        let machine = self.machine.clone();
        let prepared = match select(machine.within(|| self.prepare(&wanted.key)), counter.given_up()).await {
            Either::First(Some(Ok(prepared))) => prepared,
            Either::First(Some(Err(trouble))) => {
                counter.finish(Err(trouble));
                return None;
            }
            Either::First(None) | Either::Second(()) => {
                counter.finish(Err(Trouble::Failed));
                return None;
            }
        };
        let Prepared { path, folder, allowed, memory, shelf } = &prepared;
        let id = match &wanted.key {
            Key::Mod(id) => id.as_str(),
            Key::Script(path) => path.as_str(),
        };
        let opening = Opening {
            card: self.card,
            id,
            path: path.as_str(),
            file: wanted.file.as_ref().map(Line::as_str),
            folder,
            allowed: *allowed,
            memory: *memory,
            shelf: shelf.as_ref(),
        };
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
                    Question::Open(other) if other == wanted && waits.is_none() && next.is_none() => {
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

    async fn prepare(&mut self, key: &Key) -> Result<Prepared, Trouble> {
        let Key::Mod(id) = key else { return Err(Trouble::Refused(Refusal::Missing)) };
        let whole = self.path_of(key).await?;
        let mut file =
            file::Reader::open(self.card, path(whole.as_str()).map_err(file::trouble)?).await.map_err(file::trouble)?;
        let mut room = [0; LONGEST_CARD];
        let package = Package::look(&mut file, &mut room).await.map_err(file::refused)?;
        // The file could be another one since the list was made.
        if package.card.id != id.as_str() {
            return Err(Trouble::NotFound);
        }
        let mut files = Files::new(self.card);
        let known = self.grants.find(&mut files, &package).await.map_err(file::trouble)?;
        let allowed = known.allowed().ok_or(Trouble::Unsigned)?;
        let folder = known.folder.ok_or(Trouble::Refused(Refusal::Damaged))?;
        old::take_over(&mut files, &package.card, &folder).await.map_err(file::trouble)?;
        Ok(Prepared { path: whole, folder, allowed, memory: package.memory(), shelf: package.shelf() })
    }

    /// Where the file of this one is, from `/ext` on.
    async fn path_of(&mut self, key: &Key) -> Result<Line, Trouble> {
        let count = self.count().await?;
        let record = self.index.find(&mut Files::new(self.card), count, key).await?;
        Ok(Line::from_format(format_args!("{APPS}/{}", record.path.as_str())))
    }

    async fn count(&mut self) -> Result<u16, Trouble> {
        let Self { index, card, machine, .. } = self;
        apart(|| index.count(*card, machine.language(), || machine.room())).await
    }
}

fn answer(end: Result<Option<Next>, Trouble>) -> Result<Answer, Trouble> {
    end.map(|next| next.map_or(Answer::Done, Answer::Next))
}
