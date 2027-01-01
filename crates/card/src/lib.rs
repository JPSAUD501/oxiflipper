// SPDX-License-Identifier: GPL-3.0-only

//! The one who has the SD card. It notices a card that goes in or out, gets it ready, and lends its files to whoever
//! asks, one at a time and in the order in which they asked.
//!
//! [`Keeper::files`] gives the whole [`Storage`] until it is dropped, so a turn is for one call or a few, and not for as
//! long as a file is used: a [`File`](oxiflipper_storage::File) stays good from one turn to the next, and so many can be
//! open. A [`Save`](oxiflipper_storage::Save) keeps its turn until it is finished, and so does [`Keeper::measure`]. A
//! format does not: whoever asks meanwhile hears [`Error::InUse`].
//!
//! [`Keeper::hold`] gives one file for longer than a turn. While somebody has it, everybody else hears that it is
//! [in use](Error::InUse), whichever way they get to the files.
//!
//! Whatever takes more than a question is a [`Job`], and each is plain code that has the card until it is done. What is
//! around it only waits for the turn.
//!
//! What the card is comes from the files too: its name, its size and its file system from the storage, and its maker and its
//! number from [`Storage::card`]. Whoever needs its blocks, as a computer does over USB, unmounts it within the turn.
//! When that turn ends, the card is mounted again.
//!
//! The storage is one of a [`Disk`], so that the code of the same one opens the disk images of a job.
//!
//! Any call can be dropped. What it left halfway is put right by the next one, or by [`Keeper::run`] when there is none.
//!
//! A card that comes can have [drafts](oxiflipper_storage::is_draft) from before it was pulled out or the power went. Those
//! in the root go before anybody has the files, so none of them is being written. Those of the apps go after that, one app
//! at a time and only while no app is open: one that is can go on with its own.

#![no_std]
#![forbid(unsafe_code)]

mod drafts;
mod held;
mod news;
mod speed;

use core::cell::RefCell;
use core::ops::{Deref, DerefMut};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::RawMutex},
    signal::Signal,
};
use oxiflipper_ports::Disk;
use oxiflipper_storage::{
    Act, Error, Format, Place, Stamp, Storage, System, Volume,
    sd::{Card, Identity, Slot},
};
use oxiflipper_turns::{Rest, Turn, Turns};

use held::Hold;
use news::News;

pub use held::Held;
pub use news::{Listener, Seen};
pub use speed::{Piece, SIZES, Speed};

/// What the keeper needs to know of the world, besides the slot itself.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Outside {
    /// What the contact in the slot says at this moment.
    fn has_card(&self) -> bool;
    /// In microseconds, and it may go round.
    fn now(&self) -> u32;
    /// The date that files get.
    fn date(&self) -> Stamp;
    async fn wait(&self, millis: u32);
    /// Whether an app is open. It says so before the app writes anything, and until it can write no more.
    fn has_open_app(&self) -> bool;
}

/// All that is known of the card. [`Seen`] is what most have to know of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Empty,
    /// There is a card, and it is being prepared.
    Starting,
    /// Somebody formats it, which can take a while.
    Formatting,
    /// The identity tells a card that came back from another one.
    Ready {
        system: System,
        identity: Identity,
    },
    /// It cannot be used. It is tried again when someone asks, or when it was out.
    Unread {
        step: Step,
        error: Error,
    },
    /// The person asked to take it out, and it is still there.
    Released,
}

/// How far a card came that cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It does not answer, or not with what a card answers.
    Start,
    /// It gives no block that it was asked for.
    Read,
    /// It can be read, and no file system that we know is on it. It can be formatted.
    FileSystem,
}

/// In milliseconds. How often the contact is looked at, because it has no interrupt, and how long it has to stay the
/// same to count, because it bounces.
const LOOK: u32 = 200;
const BOUNCE: u32 = 20;
/// How long after the last use the card gets what makes its next start faster.
const IDLE: u32 = 2000;
/// A card that does not start is tried so often, with a pause in between, in microseconds. Each time its power is cut too,
/// unless the header needs it.
const TRIES: u32 = 3;
const PAUSE: u32 = 500_000;

const LABEL: &str = "Flipper SD";

pub struct Keeper<M: RawMutex, S, O> {
    part: Turns<M, Part<S>>,
    outside: O,
    news: Mutex<M, RefCell<News>>,
    /// Somebody used the card, or the contact changed.
    work: Signal<M, ()>,
    hold: Mutex<M, Hold>,
}

/// An image on the card has the same code, so that is of a [`Disk`].
type OfCard<S> = Disk<'static, Card<S>>;

struct Part<S> {
    storage: Storage<OfCard<S>>,
    left: Left,
}

/// What goes from the card when nobody waits for it.
struct Left {
    /// The file of a measurement that did not end.
    has_test_file: bool,
    /// The next app whose drafts of before go.
    apps: Option<Place>,
}

impl Left {
    const NOTHING: Self = Self { has_test_file: false, apps: None };
}

/// One thing that the keeper does with the card.
enum Job<'j> {
    /// Gets a new card ready, or does what is left to do with the one that is there.
    Look {
        is_idle: bool,
        after: &'j mut After,
    },
    Release,
    UseAgain,
    StartFormat(&'j mut Format),
    Format(&'j mut Format),
    Measure(&'j mut Piece, &'j mut dyn FnMut(Speed)),
}

/// How it goes on after a look.
#[derive(Default)]
struct After {
    has_more: bool,
    was_used: bool,
}

impl<S> Rest for Part<S> {
    /// The storage finishes by itself what was dropped, at the start of the next call.
    fn rest(&mut self) {}
}

/// The files of the card, until this is dropped.
pub struct Files<'k, M: RawMutex, S> {
    part: Turn<'k, M, Part<S>>,
    work: &'k Signal<M, ()>,
}

impl<M: RawMutex, S> Deref for Files<'_, M, S> {
    type Target = Storage<OfCard<S>>;

    fn deref(&self) -> &Self::Target {
        &self.part.storage
    }
}

impl<M: RawMutex, S> DerefMut for Files<'_, M, S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.part.storage
    }
}

impl<M: RawMutex, S> Drop for Files<'_, M, S> {
    fn drop(&mut self) {
        self.work.signal(());
    }
}

impl<M: RawMutex, S: Slot, O: Outside> Keeper<M, S, O> {
    pub fn new(slot: S, outside: O) -> Self {
        Self {
            part: Turns::new(Part { storage: Storage::new(Disk::Card(Card::new(slot))), left: Left::NOTHING }),
            outside,
            news: Mutex::new(RefCell::new(News::new())),
            work: Signal::new(),
            hold: Mutex::new(Hold::Free),
        }
    }

    fn told(&self) -> Option<State> {
        self.news.lock(|news| news.borrow().state)
    }

    pub fn state(&self) -> State {
        self.told().unwrap_or(State::Empty)
    }

    /// To hear of each change once.
    pub const fn listen(&self) -> Listener<'_, M> {
        Listener::new(&self.news)
    }

    /// Waits for a turn with the files. While a card is prepared that can take some seconds, and [`Keeper::state`] says
    /// so before. When there is no card, every call of the storage gives [`Error::Gone`]. In the moment before that was
    /// noticed, one can still be answered with what was read before.
    pub async fn files(&self) -> Files<'_, M, S> {
        // When the device starts, nobody hears that there is no card before the slot was looked at.
        while self.told().is_none() {
            self.outside.wait(BOUNCE).await;
        }
        let mut part = self.part.take().await;
        part.storage.set_now(self.outside.date());
        part.storage.in_pieces(false);
        if self.hold.lock(|hold| hold.is_over()) {
            part.storage.let_go();
        }
        Files { part, work: &self.work }
    }

    /// Does a job when its turn comes. It waits for a format to end, which others only hear of.
    async fn turn(&self, job: &mut Job<'_>) -> Result<(), Error> {
        loop {
            let mut files = self.files().await;
            if matches!(job, Job::Format(_)) || self.state() != State::Formatting {
                return self.with(&mut files.part, job).await;
            }
            drop(files);
            self.outside.wait(BOUNCE).await;
        }
    }

    async fn with(&self, part: &mut Part<S>, job: &mut Job<'_>) -> Result<(), Error> {
        let Part { storage, left } = part;
        storage.run(&mut |card| self.does(card, left, job)).await
    }

    /// Lets go of the card, for the person to take it out, or for the device to turn off. It waits for whoever has the
    /// files. When this gives an error, the card is let go of too.
    pub async fn release(&self) -> Result<(), Error> {
        self.turn(&mut Job::Release).await
    }

    /// Prepares a card that was released, or that could not be read.
    pub async fn use_again(&self) -> Result<(), Error> {
        self.turn(&mut Job::UseAgain).await
    }

    /// Deletes everything on the card, and makes it ready for files. `progress` gets how much is done, up to 100. It takes
    /// a turn for each piece. When it is dropped, the card is mounted again, with what is left on it. It is refused while
    /// somebody [holds](Self::hold) a file.
    pub async fn format(&self, progress: &mut dyn FnMut(u8)) -> Result<(), Error> {
        let mut formatting = self.start_format().await?;
        loop {
            let percent = formatting.go_on().await?;
            progress(percent);
            if percent == 100 {
                return Ok(());
            }
        }
    }

    /// The same one piece at a time, for who has something else to do between them.
    pub async fn start_format(&self) -> Result<Formatting<'_, M, S, O>, Error> {
        let mut format = Format::NOTHING;
        self.turn(&mut Job::StartFormat(&mut format)).await?;
        Ok(Formatting { keeper: self, format })
    }

    /// Measures how fast files are written and read, in pieces of each of the [`SIZES`]. `each` gets one after the other.
    /// Nothing of it stays. When the card is pulled out meanwhile, it goes when it comes again. Whoever asks lends the
    /// `piece`, whatever is in it.
    pub async fn measure(&self, piece: &mut Piece, each: &mut dyn FnMut(Speed)) -> Result<(), Error> {
        self.turn(&mut Job::Measure(piece, each)).await
    }

    /// Notices the cards that go in and out, and looks after the one that is there. Nothing works without it.
    pub async fn run(&self) -> ! {
        let has_card = self.look_first().await;
        join(self.watch_the_contact(has_card), self.look_after_the_card()).await.0
    }

    /// Keeps the files until the card that was in the slot at the start is ready. So whoever asks meanwhile waits for it.
    async fn look_first(&self) -> bool {
        let mut part = self.part.take().await;
        let has_card = loop {
            let has_card = self.outside.has_card();
            if self.stays(has_card).await {
                break has_card;
            }
        };
        self.notice(has_card);
        // Whatever is wrong with the card, the state says it.
        _ = self.with(&mut part, &mut Job::Look { is_idle: false, after: &mut After::default() }).await;
        has_card
    }

    async fn watch_the_contact(&self, had_card: bool) -> ! {
        let mut had_card = had_card;
        loop {
            self.outside.wait(LOOK).await;
            let has_card = self.outside.has_card();
            if has_card != had_card && self.stays(has_card).await {
                had_card = has_card;
                self.notice(has_card);
            }
        }
    }

    fn notice(&self, has_card: bool) {
        self.say(if has_card { State::Starting } else { State::Empty });
        self.work.signal(());
    }

    async fn stays(&self, has_card: bool) -> bool {
        for _ in 0..3 {
            self.outside.wait(BOUNCE).await;
            if self.outside.has_card() != has_card {
                return false;
            }
        }
        true
    }

    async fn look_after_the_card(&self) -> ! {
        let mut after = After::default();
        loop {
            let is_idle = if after.has_more {
                true
            } else if after.was_used {
                matches!(select(self.work.wait(), self.outside.wait(IDLE)).await, Either::Second(()))
            } else {
                self.work.wait().await;
                false
            };
            // Not as files, or it would give itself work.
            let mut part = self.part.take().await;
            after = After::default();
            // Whatever is wrong with the card, the next one who asks is told.
            _ = self.with(&mut part, &mut Job::Look { is_idle, after: &mut after }).await;
        }
    }

    /// Does a job. When whoever wanted it goes away, this fails with [`Error::Unfinished`] at the next thing that the card is
    /// asked for, and whoever looks after the card goes on with what it left.
    fn does(&self, card: &mut Volume<OfCard<S>>, left: &mut Left, job: &mut Job<'_>) -> Result<(), Error> {
        match job {
            Job::Look { is_idle, after } => self.look(card, left, *is_idle, after),
            Job::Release => {
                if self.state() == State::Empty {
                    return Err(Error::Gone);
                }
                let result = if card.system().is_some() { card.act(Act::Unmount) } else { Ok(()) };
                self.conclude(State::Released);
                result
            }
            Job::UseAgain => {
                if matches!(self.state(), State::Ready { .. }) && card.system().is_some() {
                    return Ok(());
                }
                self.begin(State::Starting)?;
                self.mount(card, left)
            }
            Job::StartFormat(format) => {
                if card.is_held() {
                    return Err(Error::InUse);
                }
                self.begin(State::Formatting)?;
                // Two cards should not get the same one, and hardly can: it is made of the day and the microsecond.
                let serial = self.outside.date().packed().rotate_right(16) ^ self.outside.now();
                let result = card.act(Act::StartFormat(LABEL, serial, format));
                if result.is_ok() { Ok(()) } else { self.end_format(card, result) }
            }
            Job::Format(format) => {
                card.in_pieces(true);
                let result = card.act(Act::GoOnFormatting(format));
                if result.is_ok() && format.percent() < 100 { Ok(()) } else { self.end_format(card, result) }
            }
            Job::Measure(piece, each) => {
                speed::measure(card, &mut left.has_test_file, piece, &|| self.outside.now(), *each)
            }
        }
    }

    fn look(
        &self,
        card: &mut Volume<OfCard<S>>,
        left: &mut Left,
        is_idle: bool,
        after: &mut After,
    ) -> Result<(), Error> {
        card.set_now(self.outside.date());
        card.in_pieces(false);
        match (self.state(), card.system()) {
            // Also when it was pulled out in the middle of a format.
            (State::Empty | State::Released, _) => return card.act(Act::Unmount),
            (State::Starting, _) | (State::Ready { .. }, None) => {
                self.say(State::Starting);
                self.mount(card, left)?;
                (after.has_more, after.was_used) = (true, !is_idle);
            }
            (State::Ready { .. }, Some(_)) => {
                after.was_used = !is_idle;
                if core::mem::take(&mut left.has_test_file) {
                    return card.act(Act::Delete(speed::NAME));
                }
                card.in_pieces(true);
                if let Some(place) = left.apps
                    && !self.outside.has_open_app()
                {
                    after.was_used = true;
                    match drafts::clear_app(card, place) {
                        Ok(next) => left.apps = next,
                        Err(Error::Unfinished) => {}
                        Err(_) => left.apps = None,
                    }
                    after.has_more = left.apps.is_some();
                } else if is_idle {
                    after.has_more = card.act(Act::Rest) == Err(Error::Unfinished);
                }
            }
            (State::Formatting | State::Unread { .. }, _) => {}
        }
        Ok(())
    }

    /// Says what goes on with the card, if there is one.
    fn begin(&self, state: State) -> Result<(), Error> {
        if self.state() == State::Empty {
            return Err(Error::Gone);
        }
        self.say(state);
        Ok(())
    }

    fn mount(&self, card: &mut Volume<OfCard<S>>, left: &mut Left) -> Result<(), Error> {
        *left = Left::NOTHING;
        let mut result = card.act(Act::Mount);
        for _ in 1..TRIES {
            // Trying again finds no file system where there is none.
            let is_final = matches!(result, Ok(()) | Err(Error::Unknown | Error::Corrupt | Error::Unfinished));
            if is_final || self.state() == State::Empty {
                break;
            }
            if let Disk::Card(card) = card.card() {
                card.pause(PAUSE)?;
            }
            result = card.act(Act::Mount);
        }
        if result.is_ok() {
            // A card that no longer takes a write is still good to read from.
            if let Err(Error::Unfinished) = drafts::clear(card, "") {
                return Err(Error::Unfinished);
            }
            left.apps = Some(Place::START);
        }
        if result != Err(Error::Unfinished) {
            self.conclude(outcome(card, result));
        }
        result
    }

    fn end_format(&self, card: &mut Volume<OfCard<S>>, result: Result<(), Error>) -> Result<(), Error> {
        match self.state() {
            // Whoever wanted it went away, and the card is looked at again.
            State::Formatting if result == Err(Error::Unfinished) => self.notice(true),
            State::Formatting => self.say(outcome(card, result)),
            // It is out, or it was and is prepared again.
            _ => return result.and(Err(Error::Gone)),
        }
        result
    }

    /// Says what came of the card, unless it was pulled out meanwhile.
    fn conclude(&self, state: State) {
        if self.state() != State::Empty {
            self.say(state);
        }
    }

    fn say(&self, state: State) {
        self.news.lock(|news| news.borrow_mut().say(state));
    }
}

fn outcome<S: Slot>(card: &mut Volume<OfCard<S>>, result: Result<(), Error>) -> State {
    let system = card.system();
    let identity = card.card().card().and_then(Card::identity);
    match (result, system, identity) {
        (Ok(()), Some(system), Some(identity)) => State::Ready { system, identity },
        (Err(error @ (Error::Unknown | Error::Corrupt)), ..) => State::Unread { step: Step::FileSystem, error },
        (result, ..) => State::Unread {
            step: if identity.is_some() { Step::Read } else { Step::Start },
            error: result.err().unwrap_or(Error::Gone),
        },
    }
}

/// A format that goes on. When it is dropped before its end, the card is mounted again, with what is left on it.
pub struct Formatting<'k, M: RawMutex, S: Slot, O: Outside> {
    keeper: &'k Keeper<M, S, O>,
    format: Format,
}

impl<M: RawMutex, S: Slot, O: Outside> Formatting<'_, M, S, O> {
    /// Does the next piece, and gives how much is done. With 100 there is a file system.
    pub async fn go_on(&mut self) -> Result<u8, Error> {
        self.keeper.turn(&mut Job::Format(&mut self.format)).await?;
        Ok(self.format.percent())
    }
}

impl<M: RawMutex, S: Slot, O: Outside> Drop for Formatting<'_, M, S, O> {
    fn drop(&mut self) {
        if self.keeper.state() == State::Formatting {
            self.keeper.notice(true);
        }
    }
}
