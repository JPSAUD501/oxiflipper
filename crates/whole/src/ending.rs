// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::Cell, future::pending};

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
    /// From 1 on, so that an end that nobody asked for is all zeros, which takes no flash.
    Off = 1,
    Again,
    /// ST's bootloader, for a computer.
    Bootloader,
    /// Our recovery, which can install what is on the card too.
    Recovery,
    /// Installs the package that the card names.
    Updater,
}

/// What becomes of the settings and of all else that the device keeps for itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Settings {
    Kept,
    /// The next start says this, when they are gone. None is for them alone, without the card.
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
    /// Erases them, and leaves for the next start what it says then. With none it says that only they are gone.
    async fn erase_settings(&self, tells: Option<Wiped>);
    /// Until nothing is open on it.
    async fn release_card(&self);
    /// Until none of them sends.
    async fn rest_radios(&self);
    /// Until nothing shines. Some lights go on through a restart, and nobody after it knows of them.
    async fn put_lights_out(&self);
}

/// What the end waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Work(Kind),
    Settings,
    Card,
    Radios,
    Lights,
}

impl Step {
    /// For the log.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Work(Kind::Job) => "a job",
            Self::Work(Kind::Guest) => "an app or a script",
            Self::Work(Kind::Critical) => "work that cannot stop",
            Self::Settings => "writing the settings",
            Self::Card => "the card",
            Self::Radios => "a radio",
            Self::Lights => "a light",
        }
    }

    /// In this order. The settings come after the work, because a job may keep something as it ends, and one that erases asks
    /// for it before it ends.
    const ALL: [Self; 7] = [
        Self::Work(Kind::Job),
        Self::Work(Kind::Guest),
        Self::Work(Kind::Critical),
        Self::Settings,
        Self::Card,
        Self::Radios,
        Self::Lights,
    ];

    /// In milliseconds, when the device was told to end this long ago. Writing the settings can wait three seconds for the
    /// second core, which reads the same flash. The others are starting points.
    const fn limit(self, ago: u64) -> u64 {
        match self {
            Self::Work(kind) => kind.limit().saturating_sub(ago),
            Self::Settings => 3_500,
            Self::Card => 3_000,
            Self::Radios | Self::Lights => 1_000,
        }
    }
}

/// The one end of the device.
pub struct Ending<M: RawMutex> {
    /// There is none until somebody asks.
    end: Watch<M, End, LISTENERS>,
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
            end: Watch::new(),
            working: Mutex::new([const { Cell::new(0) }; Kind::ALL.len()]),
            rested: Signal::new(),
        }
    }

    /// Tells the device to end. The first who asks decides what comes after it. What somebody wants erased is erased
    /// whoever asked first, because a person said yes to that.
    pub fn ask(&self, end: End) {
        self.end.sender().send_modify(|first| match first {
            Some(first) if first.settings == Settings::Kept => first.settings = end.settings,
            Some(_) => {}
            None => *first = Some(end),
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
        self.end.try_get().is_some()
    }

    /// Waits until the device is told to end. Whoever has something going on ends it then.
    pub async fn begun(&self) {
        match self.end.receiver() {
            Some(mut end) => _ = end.get().await,
            // One too many. It is never told, so what it has going on is left to its limit.
            None => pending().await,
        }
    }

    /// Waits until somebody asks, ends everything, and says what comes now. There is one that does this. `late` hears of
    /// each that did not get there in time.
    pub async fn run(&self, clock: &dyn Clock, parts: &impl Parts, late: &mut dyn FnMut(Step)) -> Next {
        self.begun().await;
        let start = clock.now();
        for step in Step::ALL {
            let limit = step.limit(clock.now().saturating_sub(start));
            if clock.within(limit, || self.rests(step, parts)).await.is_none() {
                late(step);
            }
        }
        self.end.try_get().map_or(Next::Off, |end| end.next)
    }

    async fn rests(&self, step: Step, parts: &impl Parts) {
        match step {
            Step::Work(kind) => self.no_more(kind).await,
            Step::Settings => match self.end.try_get().map(|end| end.settings) {
                Some(Settings::Erased(tells)) => parts.erase_settings(tells).await,
                Some(Settings::Kept) | None => parts.write_settings().await,
            },
            Step::Card => parts.release_card().await,
            Step::Radios => parts.rest_radios().await,
            Step::Lights => parts.put_lights_out().await,
        }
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
