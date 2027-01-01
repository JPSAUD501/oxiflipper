// SPDX-License-Identifier: GPL-3.0-only

//! What `update` asks for: a package that is on the card, and a copy of the settings that Momentum knows as `/int`. A task
//! of its own does it, because it takes a while and the command line goes on meanwhile.
//!
//! Whoever is on the cable may have been trusted for all that comes, but not with this: the person says yes on the device to
//! each package, after it was read to its end and they saw what speaks against it.

use core::cell::{Cell, RefCell};

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, with_timeout};
use oxiflipper_device::{
    Path,
    updates::{Updates as Door, Work},
};
use oxiflipper_packages::{Against, Agreed, OnCard, Place, Weighed, Yes};
use oxiflipper_ports::{Card, Permit};
use oxiflipper_services::log::Level;
use oxiflipper_stays::Stays;
use oxiflipper_update::{Files as _, Reason, Workspace, restore_settings, save_settings};
use oxiflipper_updating::Reader;
use oxiflipper_whole::Kind;

use super::{
    files::OwnDesk,
    update::{Unweighed, Updates},
};
use crate::{arena::Arena, kept::Kept, log, placed::Placed, platform::ending};

/// As long as the command line waits for any other answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(60);

pub type End = Result<(), Why>;

/// What [`Why::words`] says.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Why {
    NoPlace,
    Unreadable,
    NoMemory,
    NotAllowed,
    NobodyAnswered,
    StillHere,
    TurnsOff,
    LowBattery,
    NoUpdater,
    Package(Reason),
}

pub struct Updating {
    updates: Updates,
    arena: &'static Arena,
    /// Where the file is, from the root of the card. None when there can be no such file.
    place: RefCell<Option<Place>>,
    wanted: Signal<NoopRawMutex, Work>,
    /// Nobody waits for the last one any more.
    stopped: Signal<NoopRawMutex, ()>,
    ended: Cell<Option<End>>,
    /// The package that the person is asked about.
    offer: RefCell<Option<Weighed>>,
    /// How the person reads who said yes, for the updater. None is a no.
    answer: Signal<NoopRawMutex, Option<Reader>>,
    /// The other end was told, and the device may go.
    goes: Signal<NoopRawMutex, ()>,
}

/// The person said yes on the display. Only [`Updating::agree`] lets one be made.
struct Agreement;
impl Permit for Agreement {}

/// The question goes away, however the wait for its answer ends.
struct Asking<'u>(&'u Updating);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.offer.take();
    }
}

impl Updating {
    pub const fn new(updates: Updates, arena: &'static Arena) -> Self {
        Self {
            updates,
            arena,
            place: RefCell::new(None),
            wanted: Signal::new(),
            stopped: Signal::new(),
            ended: Cell::new(None),
            offer: RefCell::new(None),
            answer: Signal::new(),
            goes: Signal::new(),
        }
    }

    /// Whether the person is asked about a package now.
    pub fn asks(&self) -> bool {
        self.offer.borrow().is_some()
    }

    /// The package that they are asked about. What speaks against it has to be read to them before their yes counts.
    #[allow(dead_code, reason = "the screen that asks comes with the shell")]
    pub fn look<T>(&self, look: impl FnOnce(&Weighed) -> T) -> Option<T> {
        self.offer.borrow().as_ref().map(look)
    }

    /// The person wants it, which only what comes from a key of theirs shows.
    pub fn agree(&self, _yes: &dyn Permit, reader: Reader) {
        if self.asks() {
            self.answer.signal(Some(reader));
        }
    }

    pub fn refuse(&self) {
        if self.asks() {
            self.answer.signal(None);
        }
    }

    async fn go_on(&self, card: &dyn Card) -> ! {
        loop {
            let work = self.next().await;
            let ended = Cell::new(Some(Err(Why::NoMemory)));
            // What it keeps meanwhile is 10 KB, and most of the time there is no such work.
            if let Some(work) = Placed::new(self.arena, || async { ended.set(self.carry_out(work, card).await) }) {
                work.await;
            }
            self.ends(ended.get());
        }
    }

    pub async fn next(&self) -> Work {
        let work = self.wanted.wait().await;
        self.stopped.reset();
        work
    }

    pub fn ends(&self, ended: Option<End>) {
        if !self.stopped.signaled() {
            self.ended.set(ended);
        }
    }

    /// None when it was stopped.
    pub async fn carry_out(&self, work: Work, card: &dyn Card) -> Option<End> {
        match work {
            // It would leave some settings of each, so it goes on to its end, also when nobody waits for it.
            Work::Restore => Some(self.restore(card).await),
            Work::Backup => {
                let ended = until(self.stopped.wait(), self.back_up(card)).await;
                if ended != Some(Ok(())) {
                    self.clean(card).await;
                }
                ended
            }
            Work::Check => until(self.stopped.wait(), self.install(card)).await,
        }
    }

    fn place(&self) -> Result<Place, Why> {
        self.place.borrow().clone().ok_or(Why::NoPlace)
    }

    /// It only comes back with a reason why not.
    async fn install(&self, card: &dyn Card) -> End {
        let weighed = self.updates.weigh(card, &self.place()?, &|_, _| {}).await.map_err(|why| match why {
            Unweighed::Card(_) => Why::Unreadable,
            Unweighed::NoMemory => Why::NoMemory,
        })?;
        let Against { has_other_options, is_unsigned, .. } = weighed.against;
        let agreed = Agreed { other_options: has_other_options, unsigned: is_unsigned };
        if weighed.against.stops(agreed) {
            return Err(against(&weighed.against));
        }
        self.answer.reset();
        *self.offer.borrow_mut() = Some(weighed.clone());
        let asking = Asking(self);
        let reader = match with_timeout(ANSWER_WITHIN, self.answer.wait()).await {
            Ok(Some(reader)) => reader,
            Ok(None) => return Err(Why::NotAllowed),
            Err(_) => return Err(Why::NobodyAnswered),
        };
        drop(asking);
        self.goes.reset();
        self.ended.set(Some(Ok(())));
        self.goes.wait().await;
        let yes = Yes { permit: &Agreement, agreed, by_program: true, reader };
        let stayed = self.updates.hand_over(card, &weighed, yes).await;
        log::say!(Level::Error, "update", "the device is still here: {stayed:?}");
        Err(Why::StillHere)
    }

    async fn back_up(&self, card: &dyn Card) -> End {
        let place = self.place()?;
        let files = &mut OnCard::new(card, None);
        // Those of this firmware are not among the files of Momentum until this writes them there.
        self.updates.ports(card).own.write(files).await.map_err(|_| Why::Package(Reason::CardWrite))?;
        let saved = save_settings(files, place.as_str(), |_| false, &mut [0; 512]).await;
        saved.map(|_| ()).map_err(Why::Package)
    }

    /// Takes away the half of a copy.
    async fn clean(&self, card: &dyn Card) {
        if let Ok(place) = self.place() {
            // There is none when it did not get that far.
            _ = OnCard::new(card, None).delete(half_of(place.as_str()).as_str()).await;
        }
    }

    async fn restore(&self, card: &dyn Card) -> End {
        let place = self.place()?;
        let _working = ending::begin(Kind::Critical).ok_or(Why::TurnsOff)?;
        let mut work = Kept::new(self.arena, || const { Workspace::new() }).ok_or(Why::NoMemory)?;
        restore_settings(&mut OnCard::new(card, None), place.as_str(), &mut work).await.map_err(Why::Package)?;
        self.updates.ports(card).own.chosen.restored();
        Ok(())
    }
}

/// None when it was stopped.
async fn until(stopped: impl Future<Output = ()>, work: impl Future<Output = End>) -> Option<End> {
    match select(stopped, work).await {
        Either::First(()) => None,
        Either::Second(end) => Some(end),
    }
}

#[embassy_executor::task]
pub async fn run(updating: &'static Updating, desk: OwnDesk) {
    let mut desk = desk;
    updating.go_on(desk.card()).await
}

impl Door for &'static Updating {
    fn start(&mut self, work: Work, path: &str) {
        let place = Path::read(path).ok().and_then(|path| {
            let path = path.on_card().trim_start_matches('/');
            // One that is cut would be another file, and this is the longest that there is.
            let has_room = half_of(path).as_str().len() == path.len() + HALF.len();
            (!path.is_empty() && has_room).then(|| Place::of(path))
        });
        *self.place.borrow_mut() = place;
        self.ended.set(None);
        self.wanted.signal(work);
    }

    fn ended(&mut self) -> Option<Result<(), &'static str>> {
        Some(self.ended.take()?.map_err(Why::words))
    }

    fn stop(&mut self) {
        self.wanted.reset();
        self.stopped.signal(());
        // At once, so that nobody is asked about a package that is not wanted any more.
        self.offer.take();
        self.ended.set(None);
    }

    fn restart(&mut self) {
        self.goes.signal(());
    }
}

/// As [`save_settings`] has it.
const HALF: &str = ".new";

const fn against(against: &Against) -> Why {
    match against.problem {
        Some(problem) => Why::Package(problem.reason),
        None if against.battery.is_some() => Why::LowBattery,
        // What is left was agreed to.
        None => Why::NoUpdater,
    }
}

impl Why {
    /// For whoever typed the command.
    const fn words(self) -> &'static str {
        let reason = match self {
            Self::NoPlace => return "There is no such place on the SD card",
            Self::Unreadable => return "The package cannot be read",
            Self::NoMemory => return "Something else on the Flipper has the memory that this needs",
            Self::NotAllowed => return "Not allowed on the Flipper",
            Self::NobodyAnswered => return "Nobody answered on the Flipper",
            Self::StillHere => return "It did not start again",
            Self::TurnsOff => return "The Flipper turns off",
            Self::LowBattery => return "The battery is too low, so the Flipper has to be plugged in",
            Self::NoUpdater => return "There is no updater of Oxiflipper on the SD card",
            Self::Package(reason) => reason,
        };
        match reason {
            Reason::NotWhole => "It is not whole",
            Reason::Damaged => "It is damaged",
            Reason::OtherModel(_) => "It is for other hardware",
            Reason::TooOld(_) => "It is too old",
            Reason::Outside => "It would write where nothing may be written",
            Reason::CardRead => "The SD card cannot be read",
            Reason::CardWrite => "The SD card cannot be written to",
            Reason::NoRoom(_) => "The SD card has no room for it",
            Reason::NotWritten | Reason::NotEqual => "The chip did not take it",
            Reason::ChipOptions => "The chip is not set up as usual",
            Reason::Unknown => "Nobody knows why",
        }
    }
}

/// What a copy of the settings is called until it is whole.
fn half_of(path: &str) -> Place {
    Place::from_format(format_args!("{path}{HALF}"))
}
