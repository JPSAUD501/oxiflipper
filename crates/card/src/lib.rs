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
//! What the card is comes from there too: its name, its size and its file system from the storage, and its maker and its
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

use core::ops::{Deref, DerefMut};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::RawMutex},
    signal::Signal,
    watch::Watch,
};
use oxiflipper_ports::Disk;
use oxiflipper_storage::{
    Error, Format, Place, Stamp, Storage, System,
    sd::{Card, Identity, Slot},
};
use oxiflipper_turns::{Rest, Turn, Turns};

use held::Hold;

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

/// How many can listen at once: the interface, two sessions with a program, and what is read again from a new card.
const LISTENERS: usize = 8;

/// In milliseconds. How often the contact is looked at, because it has no interrupt, and how long it has to stay the
/// same to count, because it bounces.
const LOOK: u32 = 200;
const BOUNCE: u32 = 20;
/// How long after the last use the card gets what makes its next start faster.
const IDLE: u32 = 2000;
/// A card that does not start is tried so often, with a pause in between. Each time its power is cut too, unless the
/// header needs it.
const TRIES: u32 = 3;
const PAUSE: u32 = 500;

const LABEL: &str = "Flipper SD";

pub struct Keeper<M: RawMutex, S, O> {
    part: Turns<M, Part<S>>,
    outside: O,
    /// There is none until somebody looked at the slot.
    state: Watch<M, State, LISTENERS>,
    /// Somebody used the card, or the contact changed.
    work: Signal<M, ()>,
    hold: Mutex<M, Hold>,
}

struct Part<S> {
    storage: Storage<Disk<'static, Card<S>>>,
    /// The file of a measurement that did not end is still on the card.
    has_test_file: bool,
    /// The next app whose drafts of before go.
    apps: Option<Place>,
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
    type Target = Storage<Disk<'static, Card<S>>>;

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
            part: Turns::new(Part {
                storage: Storage::new(Disk::Card(Card::new(slot))),
                has_test_file: false,
                apps: None,
            }),
            outside,
            state: Watch::new(),
            work: Signal::new(),
            hold: Mutex::new(Hold::Free),
        }
    }

    pub fn state(&self) -> State {
        self.state.try_get().unwrap_or(State::Empty)
    }

    /// To hear of each change once. There are a few of these, and none when all are taken.
    pub fn listen(&self) -> Option<Listener<'_, M>> {
        self.state.receiver().map(Listener::new)
    }

    /// Waits for a turn with the files. While a card is prepared that can take some seconds, and [`Keeper::state`] says
    /// so before. When there is no card, every call of the storage gives [`Error::Gone`]. In the moment before that was
    /// noticed, one can still be answered with what was read before.
    pub async fn files(&self) -> Files<'_, M, S> {
        // When the device starts, nobody hears that there is no card before the slot was looked at.
        while self.state.try_get().is_none() {
            self.outside.wait(BOUNCE).await;
        }
        self.lend(self.part.take().await)
    }

    /// There is none while somebody has them or waits for them.
    pub fn try_files(&self) -> Option<Files<'_, M, S>> {
        self.state.try_get()?;
        self.part.try_take().map(|part| self.lend(part))
    }

    fn lend<'k>(&'k self, mut part: Turn<'k, M, Part<S>>) -> Files<'k, M, S> {
        part.storage.set_now(self.outside.date());
        part.storage.in_pieces(false);
        if self.hold.lock(|hold| hold.is_over()) {
            part.storage.let_go();
        }
        Files { part, work: &self.work }
    }

    /// As [`Keeper::files`], and it waits for a format to end, which others only hear of.
    async fn files_after_a_format(&self) -> Files<'_, M, S> {
        loop {
            let files = self.files().await;
            if self.state() != State::Formatting {
                return files;
            }
            drop(files);
            self.outside.wait(BOUNCE).await;
        }
    }

    /// Lets go of the card, for the person to take it out, or for the device to turn off. It waits for whoever has the
    /// files. When this gives an error, the card is let go of too.
    pub async fn release(&self) -> Result<(), Error> {
        let mut files = self.files_after_a_format().await;
        if self.state() == State::Empty {
            return Err(Error::Gone);
        }
        let result = if files.system().is_some() { files.unmount().await } else { Ok(()) };
        self.conclude(State::Released);
        result
    }

    /// Prepares a card that was released, or that could not be read.
    pub async fn use_again(&self) -> Result<System, Error> {
        let mut files = self.files_after_a_format().await;
        if let (State::Ready { system, .. }, Some(_)) = (self.state(), files.system()) {
            return Ok(system);
        }
        self.begin(State::Starting)?;
        self.mount(&mut files.part).await
    }

    /// Deletes everything on the card, and makes it ready for files. `progress` gets how much is done, up to 100. It takes
    /// a turn for each piece. When it is dropped, the card is mounted again, with what is left on it. It is refused while
    /// somebody [holds](Self::hold) a file.
    pub async fn format(&self, progress: &mut dyn FnMut(u8)) -> Result<System, Error> {
        let mut formatting = self.start_format().await?;
        loop {
            let (percent, system) = formatting.go_on().await?;
            progress(percent);
            if let Some(system) = system {
                return Ok(system);
            }
        }
    }

    /// The same one piece at a time, for who has something else to do between them.
    pub async fn start_format(&self) -> Result<Formatting<'_, M, S, O>, Error> {
        let mut files = self.files_after_a_format().await;
        if files.is_held() {
            return Err(Error::InUse);
        }
        self.begin(State::Formatting)?;
        let begun = Begun(self);
        // Two cards should not get the same one, and hardly can: it is made of the day and the microsecond.
        let date = self.outside.date();
        let day = u32::from(date.year) << 9 | u32::from(date.month) << 5 | u32::from(date.day);
        let serial = day.rotate_right(16) ^ self.outside.now();
        match files.start_format(LABEL, serial).await {
            Ok(format) => Ok(Formatting { begun, format }),
            Err(error) => Err(self.end_format(&mut files, Err(error)).err().unwrap_or(error)),
        }
    }

    fn end_format(&self, files: &mut Files<'_, M, S>, result: Result<System, Error>) -> Result<System, Error> {
        match self.state() {
            State::Formatting => self.say(self.outcome(files, result)),
            // It is out, or it was and is prepared again.
            _ => return result.or(Err(Error::Gone)),
        }
        result
    }

    /// Measures how fast files are written and read, in pieces of each of the [`SIZES`]. `each` gets one after the other.
    /// Nothing of it stays. When the card is pulled out meanwhile, it goes when it comes again. Whoever asks lends the
    /// `piece`, whatever is in it.
    pub async fn measure(&self, piece: &mut Piece, each: &mut dyn FnMut(Speed)) -> Result<(), Error> {
        let files = &mut self.files_after_a_format().await;
        let Part { storage, has_test_file, .. } = &mut *files.part;
        storage.run(|storage| speed::measure(storage, has_test_file, piece, &|| self.outside.now(), each)).await
    }

    /// Notices the cards that go in and out, and looks after the one that is there. Nothing works without it.
    pub async fn run(&self) -> ! {
        let has_card = self.look_first().await;
        join(self.watch_the_contact(has_card), self.look_after_the_card()).await.0
    }

    /// Keeps the files until the card that was in the slot at the start is ready. So whoever asks meanwhile waits for it.
    async fn look_first(&self) -> bool {
        let mut part = self.part.take().await;
        part.storage.set_now(self.outside.date());
        let has_card = loop {
            let has_card = self.outside.has_card();
            if self.stays(has_card).await {
                break has_card;
            }
        };
        self.notice(has_card);
        if has_card {
            _ = self.mount(&mut part).await;
        }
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
        let mut was_used = false;
        let mut has_more = false;
        loop {
            let is_idle = if has_more {
                true
            } else if was_used {
                matches!(select(self.work.wait(), self.outside.wait(IDLE)).await, Either::Second(()))
            } else {
                self.work.wait().await;
                false
            };
            // Not as files, or it would give itself work.
            let part = &mut self.part.take().await;
            part.storage.set_now(self.outside.date());
            part.storage.in_pieces(false);
            has_more = false;
            // Whatever is wrong with the card, the next one who asks is told.
            match (self.state(), part.storage.system()) {
                // Also when it was pulled out in the middle of a format.
                (State::Empty | State::Released, _) => _ = part.storage.unmount().await,
                (State::Starting, _) | (State::Ready { .. }, None) => {
                    self.say(State::Starting);
                    has_more = self.mount(part).await.is_ok();
                }
                (State::Ready { .. }, Some(_)) if part.has_test_file => {
                    part.has_test_file = false;
                    _ = part.storage.delete(speed::NAME).await;
                }
                (State::Ready { .. }, Some(_))
                    if let Some(place) = part.apps
                        && !self.outside.has_open_app() =>
                {
                    part.storage.in_pieces(true);
                    match part.storage.run(|storage| drafts::clear_app(storage, place)).await {
                        Ok(next) => part.apps = next,
                        Err(Error::Unfinished) => {}
                        Err(_) => part.apps = None,
                    }
                    (has_more, was_used) = (part.apps.is_some(), true);
                    continue;
                }
                (State::Ready { .. }, Some(_)) if is_idle => {
                    part.storage.in_pieces(true);
                    has_more = part.storage.rest().await == Err(Error::Unfinished);
                }
                _ => {}
            }
            was_used = !is_idle && matches!(self.state(), State::Ready { .. });
        }
    }

    /// Says what goes on with the card, if there is one.
    fn begin(&self, state: State) -> Result<(), Error> {
        if self.state() == State::Empty {
            return Err(Error::Gone);
        }
        self.say(state);
        Ok(())
    }

    async fn mount(&self, part: &mut Part<S>) -> Result<System, Error> {
        (part.has_test_file, part.apps) = (false, None);
        let mut result = part.storage.mount().await;
        for _ in 1..TRIES {
            // Trying again finds no file system where there is none.
            let is_final = matches!(result, Ok(_) | Err(Error::Unknown | Error::Corrupt));
            if is_final || self.state() == State::Empty {
                break;
            }
            self.outside.wait(PAUSE).await;
            result = part.storage.mount().await;
        }
        if result.is_ok() {
            // A card that no longer takes a write is still good to read from.
            _ = part.storage.run(|storage| drafts::clear(storage, "")).await;
            part.apps = Some(Place::START);
        }
        self.conclude(self.outcome(&mut part.storage, result));
        result
    }

    fn outcome(&self, storage: &mut Storage<Disk<'static, Card<S>>>, result: Result<System, Error>) -> State {
        let identity = storage.card().card().and_then(Card::identity);
        match (result, identity) {
            (Ok(system), Some(identity)) => State::Ready { system, identity },
            (Ok(_), None) => State::Unread { step: Step::Start, error: Error::Gone },
            (Err(error @ (Error::Unknown | Error::Corrupt)), _) => State::Unread { step: Step::FileSystem, error },
            (Err(error), Some(_)) => State::Unread { step: Step::Read, error },
            (Err(error), None) => State::Unread { step: Step::Start, error },
        }
    }

    /// Says what came of the card, unless it was pulled out meanwhile.
    fn conclude(&self, state: State) {
        if self.state() != State::Empty {
            self.say(state);
        }
    }

    fn say(&self, state: State) {
        self.state.sender().send_if_modified(|now| {
            let is_new = *now != Some(state);
            *now = Some(state);
            is_new
        });
    }
}

/// A format that goes on. When it is dropped before its end, the card is mounted again, with what is left on it.
pub struct Formatting<'k, M: RawMutex, S: Slot, O: Outside> {
    begun: Begun<'k, M, S, O>,
    format: Format,
}

impl<M: RawMutex, S: Slot, O: Outside> Formatting<'_, M, S, O> {
    /// Does the next piece, and gives how much is done, up to 100. After the last one there is a file system.
    pub async fn go_on(&mut self) -> Result<(u8, Option<System>), Error> {
        let Begun(keeper) = self.begun;
        let mut files = keeper.files().await;
        files.in_pieces(true);
        match files.go_on_formatting(&mut self.format).await {
            Ok((percent, None)) => Ok((percent, None)),
            Ok((percent, Some(system))) => Ok((percent, Some(keeper.end_format(&mut files, Ok(system))?))),
            Err(error) => Err(keeper.end_format(&mut files, Err(error)).err().unwrap_or(error)),
        }
    }
}

/// Whoever drops it leaves a card to be looked at.
struct Begun<'k, M: RawMutex, S: Slot, O: Outside>(&'k Keeper<M, S, O>);

impl<M: RawMutex, S: Slot, O: Outside> Drop for Begun<'_, M, S, O> {
    fn drop(&mut self) {
        if self.0.state() == State::Formatting {
            self.0.notice(true);
        }
    }
}
