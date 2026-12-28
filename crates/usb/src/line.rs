// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    task::Poll,
};

use embassy_futures::select::{Either, select};
use embassy_sync::waitqueue::MultiWakerRegistration;
use embassy_time::{Duration, Instant, Timer};

use crate::Gone;

/// A computer that starts over asks what the device is at once. Momentum gives it half a second five times, and then
/// comes back as if the cable had been out. Why it needs to is not said there.
const PATIENCE: Duration = Duration::from_millis(2500);

/// Whether the computer is there. The cable itself only the charger sees: here, one that is out looks like a computer
/// that sleeps.
pub struct Line {
    is_set_up: Cell<bool>,
    is_asleep: Cell<bool>,
    /// The computer lets the device wake it.
    may_wake: Cell<bool>,
    has_to_wake: Cell<bool>,
    /// Since when the computer has not asked what the device is.
    starts_over: Cell<Option<Instant>>,
    bell: RefCell<MultiWakerRegistration<2>>,
}

impl Line {
    pub(crate) const fn new() -> Self {
        Self {
            is_set_up: Cell::new(false),
            is_asleep: Cell::new(false),
            may_wake: Cell::new(false),
            has_to_wake: Cell::new(false),
            starts_over: Cell::new(None),
            bell: RefCell::new(MultiWakerRegistration::new()),
        }
    }

    /// The computer set the device up, and is awake.
    pub fn is_here(&self) -> bool {
        self.is_set_up.get() && !self.is_asleep.get()
    }

    /// The computer set the device up, and sleeps. So it looks too when the cable went out after that.
    pub fn is_asleep(&self) -> bool {
        self.is_set_up.get() && self.is_asleep.get()
    }

    pub async fn here(&self) {
        self.until(|| self.is_here().then_some(())).await;
    }

    pub async fn gone(&self) {
        self.until(|| (!self.is_here()).then_some(())).await;
    }

    /// Wakes a computer that sleeps, if it allows that. After an `Ok` it was asked to, and may take its time.
    pub(crate) async fn wake(&self) -> Result<(), Gone> {
        if self.is_here() {
            return Ok(());
        }
        if !self.is_set_up.get() || !self.may_wake.get() {
            return Err(Gone);
        }
        self.has_to_wake.set(true);
        self.ring();
        self.until(|| (!self.has_to_wake.get()).then_some(())).await;
        if self.is_asleep.get() { Err(Gone) } else { Ok(()) }
    }

    /// Waits until this gives something. It is asked again after each thing that the computer does.
    pub(crate) async fn until<R>(&self, mut look: impl FnMut() -> Option<R>) -> R {
        poll_fn(|context| {
            if let Some(found) = look() {
                return Poll::Ready(found);
            }
            self.bell.borrow_mut().register(context.waker());
            Poll::Pending
        })
        .await
    }

    /// Does this for as long as the computer is there.
    pub(crate) async fn while_here<T, E>(&self, work: impl Future<Output = Result<T, E>>) -> Result<T, Gone> {
        match select(self.gone(), work).await {
            Either::First(()) | Either::Second(Err(_)) => Err(Gone),
            Either::Second(Ok(done)) => Ok(done),
        }
    }

    pub(crate) fn ring(&self) {
        self.bell.borrow_mut().wake();
    }

    pub(crate) fn starts_over(&self, since: Option<Instant>) {
        self.starts_over.set(since);
        self.is_set_up.set(false);
        self.is_asleep.set(false);
        self.may_wake.set(false);
        self.has_to_wake.set(false);
        self.ring();
    }

    pub(crate) fn was_asked(&self) {
        self.starts_over.set(None);
        self.ring();
    }

    pub(crate) fn set_up(&self, is_set_up: bool) {
        self.is_set_up.set(is_set_up);
        self.ring();
    }

    pub(crate) fn sleeps(&self, is_asleep: bool) {
        self.is_asleep.set(is_asleep);
        // One that sleeps asks nothing.
        self.starts_over.set(None);
        self.has_to_wake.set(false);
        self.ring();
    }

    pub(crate) fn allows_waking(&self, may_wake: bool) {
        self.may_wake.set(may_wake);
    }

    pub(crate) async fn has_to_wake(&self) {
        self.until(|| self.has_to_wake.get().then_some(())).await;
    }

    /// The driver could not.
    pub(crate) fn stays_asleep(&self) {
        self.has_to_wake.set(false);
        self.ring();
    }

    /// Ends when the computer started over and then forgot to ask what the device is.
    pub(crate) async fn is_stuck(&self) {
        loop {
            let since = self.until(|| self.starts_over.get()).await;
            let goes_on = self.until(|| (self.starts_over.get() != Some(since)).then_some(()));
            if let Either::Second(()) = select(goes_on, Timer::at(since + PATIENCE)).await {
                return;
            }
        }
    }
}
