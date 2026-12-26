// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::{Future, pending},
};

use embassy_sync::{
    blocking_mutex::{Mutex, raw::RawMutex},
    signal::Signal,
    watch::Watch,
};
use oxiflipper_ports::Clock;

use crate::Wiped;

/// How many may wait at once to hear that the device ends: who runs the jobs, the app, the script and the links, and the
/// interface.
const LISTENERS: usize = 8;

/// What the device does after its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    Off,
    Again,
    /// ST's bootloader, for a computer.
    Bootloader,
    /// Installs the package that the card names.
    Updater,
}

/// What becomes of the settings and of all else that the device keeps for itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Settings {
    Kept,
    /// The next start says this, when they are gone.
    Erased(Option<Wiped>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct End {
    pub next: Next,
    pub settings: Settings,
}

impl End {
    /// All that was not written yet is written first.
    pub const fn then(next: Next) -> Self {
        Self { next, settings: Settings::Kept }
    }
}

/// What can still go on when the device is told to end. All of it hears of that at the same moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// It is told to stop, and has a second for that before it is dropped.
    Job,
    /// An app or a script. It is asked to end, as when the person closes it.
    Guest,
    /// It cannot stop without leaving something by halves, such as a card that is being formatted. The device waits for
    /// it, because what cannot be put aside without damage finishes first.
    Critical,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Job, Self::Guest, Self::Critical];

    /// In milliseconds from the moment that the device is told to end. The first two have what the runner and the person
    /// who closes an app give them, and half a second more. The last is a starting point, for a large card.
    const fn limit(self) -> u64 {
        match self {
            Self::Job => 1_500,
            Self::Guest => 2_500,
            Self::Critical => 60_000,
        }
    }
}

/// What has to rest before the device ends, one after the other. Each is dropped when it takes longer than its limit.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Parts {
    /// Until everything that was kept is in the flash.
    async fn write_settings(&self);
    /// Erases them, and leaves for the next start what it says then.
    async fn erase_settings(&self, tells: Option<Wiped>);
    /// Until nothing is open on it.
    async fn release_card(&self);
    /// Until none of them sends.
    async fn rest_radios(&self);
}

/// One that took longer than its limit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Work(Kind),
    Settings,
    Card,
    Radios,
}

impl Step {
    /// In milliseconds. Writing the settings can wait three seconds for the second core, which reads the same flash. The
    /// others are starting points.
    const SETTINGS: u64 = 3_500;
    const CARD: u64 = 3_000;
    const RADIOS: u64 = 1_000;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Ends(End),
    Over(End),
}

impl Stage {
    const fn end(self) -> End {
        let (Self::Ends(end) | Self::Over(end)) = self;
        end
    }
}

/// The one end of the device.
pub struct Ending<M: RawMutex> {
    /// There is none until somebody asks.
    stage: Watch<M, Stage, LISTENERS>,
    working: Mutex<M, [Cell<u32>; Kind::ALL.len()]>,
    /// Some work ended.
    rested: Signal<M, ()>,
}

/// Something goes on, until this is dropped.
#[must_use = "the device does not wait for it once this is dropped"]
pub struct Working<'e, M: RawMutex> {
    ending: &'e Ending<M>,
    kind: Kind,
}

impl<M: RawMutex> Drop for Working<'_, M> {
    fn drop(&mut self) {
        self.ending.count(self.kind, |count| count - 1);
        self.ending.rested.signal(());
    }
}

impl<M: RawMutex> Ending<M> {
    #[allow(clippy::new_without_default, reason = "there is one, in a static")]
    pub const fn new() -> Self {
        Self {
            stage: Watch::new(),
            working: Mutex::new([const { Cell::new(0) }; Kind::ALL.len()]),
            rested: Signal::new(),
        }
    }

    /// Tells the device to end. The first who asks decides what comes after it. What somebody wants erased is erased
    /// whoever asked first, because a person said yes to that.
    pub fn ask(&self, end: End) {
        self.stage.sender().send_if_modified(|stage| {
            let old = *stage;
            match stage {
                None => *stage = Some(Stage::Ends(end)),
                Some(Stage::Ends(first)) if first.settings == Settings::Kept => first.settings = end.settings,
                Some(_) => {}
            }
            *stage != old
        });
    }

    /// Something begins. None when the device ends, and then it must not.
    pub fn begin(&self, kind: Kind) -> Option<Working<'_, M>> {
        if self.has_begun() {
            return None;
        }
        self.count(kind, |count| count + 1);
        Some(Working { ending: self, kind })
    }

    pub fn has_begun(&self) -> bool {
        self.stage.try_get().is_some()
    }

    /// Waits until the device is told to end. Whoever has something going on ends it then.
    pub async fn begun(&self) {
        match self.stage.receiver() {
            Some(mut stage) => _ = stage.get().await,
            // One too many. It is never told, so what it has going on is left to its limit.
            None => pending().await,
        }
    }

    /// Whether nothing is left to do but the cut.
    pub fn is_over(&self) -> bool {
        matches!(self.stage.try_get(), Some(Stage::Over(_)))
    }

    /// Waits until somebody asks, ends everything, and says what comes now. There is one that does this. `late` hears of each that did not get there in
    /// time.
    pub async fn run(&self, clock: &dyn Clock, parts: &impl Parts, late: &mut dyn FnMut(Step)) -> Next {
        self.begun().await;
        let start = clock.now();
        for kind in Kind::ALL {
            let left = (start + kind.limit()).saturating_sub(clock.now());
            within(clock, left, || self.no_more(kind), || late(Step::Work(kind))).await;
        }
        // Only now, because a job may keep something as it ends, and one that erases asks for it before it ends.
        let settings = async || match self.stage.try_get().map(|stage| stage.end().settings) {
            Some(Settings::Erased(tells)) => parts.erase_settings(tells).await,
            Some(Settings::Kept) | None => parts.write_settings().await,
        };
        within(clock, Step::SETTINGS, settings, || late(Step::Settings)).await;
        within(clock, Step::CARD, || parts.release_card(), || late(Step::Card)).await;
        within(clock, Step::RADIOS, || parts.rest_radios(), || late(Step::Radios)).await;

        let next = self.stage.try_get().map_or(Next::Off, |stage| stage.end().next);
        self.stage.sender().send_modify(|stage| *stage = stage.map(|stage| Stage::Over(stage.end())));
        next
    }

    async fn no_more(&self, kind: Kind) {
        while self.working.lock(|working| working[kind as usize].get()) > 0 {
            self.rested.wait().await;
        }
    }

    fn count(&self, kind: Kind, change: impl FnOnce(u32) -> u32) {
        self.working.lock(|working| working[kind as usize].update(change));
    }
}

async fn within<F: Future<Output = ()>>(clock: &dyn Clock, limit: u64, work: impl FnOnce() -> F, late: impl FnOnce()) {
    if clock.within(limit, work).await.is_none() {
        late();
    }
}
