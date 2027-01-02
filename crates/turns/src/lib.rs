// SPDX-License-Identifier: GPL-3.0-only

//! How two that need the same part take turns with it. The rules are in docs/architecture/hardware.md.

#![no_std]
#![forbid(unsafe_code)]

use core::cell::RefCell;
use core::future::poll_fn;
use core::ops::{Deref, DerefMut};
use core::task::{Context, Poll};

use embassy_futures::yield_now;
use embassy_sync::{
    blocking_mutex::{Mutex as Shared, raw::RawMutex},
    mutex::{Mutex, MutexGuard},
    semaphore::{FairSemaphore, Semaphore, SemaphoreReleaser},
    waitqueue::WakerRegistration,
};

/// A part that can be left ready for anybody, whatever its last user was in the middle of.
pub trait Rest {
    fn rest(&mut self);
}

/// How many can wait for a part. One more has no place in the line, and asks again and again until it finds one. That
/// starves whatever is less urgent than a task, so there have to be enough places for all who may ask.
const PLACES: usize = 8;

/// A part that one has at a time, in the order in which they asked.
pub struct Turns<M: RawMutex, T: Rest> {
    line: Line<M>,
    /// Whoever is first in the line finds it free, so nobody waits here too. That wait would be there once more for each part.
    part: Mutex<M, T>,
}

/// Those who wait, whatever they wait for. It knows nothing of the part, so its code is there once for all of them.
struct Line<M: RawMutex> {
    /// Embassy's mutex remembers only one that waits, and two would wake each other without end.
    queue: FairSemaphore<M, PLACES>,
    wishes: Shared<M, RefCell<Wishes>>,
}

type First<'t, M> = SemaphoreReleaser<'t, FairSemaphore<M, PLACES>>;

/// Who waits, for the one that has the part.
struct Wishes {
    count: usize,
    owner: WakerRegistration,
}

/// One that waits, until this is dropped.
struct Wish<'t, M: RawMutex>(&'t Shared<M, RefCell<Wishes>>);

impl<'t, M: RawMutex> Wish<'t, M> {
    fn new(wishes: &'t Shared<M, RefCell<Wishes>>) -> Self {
        wishes.lock(|wishes| {
            let mut wishes = wishes.borrow_mut();
            wishes.count += 1;
            wishes.owner.wake();
        });
        Self(wishes)
    }
}

impl<M: RawMutex> Drop for Wish<'_, M> {
    fn drop(&mut self) {
        self.0.lock(|wishes| wishes.borrow_mut().count -= 1);
    }
}

impl<M: RawMutex, T: Rest> Turns<M, T> {
    /// It is at rest from here on.
    pub fn new(mut part: T) -> Self {
        part.rest();
        let wishes = Wishes { count: 0, owner: WakerRegistration::new() };
        let line = Line { queue: FairSemaphore::new(1), wishes: Shared::new(RefCell::new(wishes)) };
        Self { line, part: Mutex::new(part) }
    }

    /// Ready once somebody waits for the part. Only the one that has it asks, when it can do without: it drops its turn
    /// then.
    pub async fn wanted(&self) {
        self.line.wanted().await;
    }

    pub async fn take(&self) -> Turn<'_, M, T> {
        let place = self.line.first().await;
        let Ok(part) = self.part.try_lock() else {
            unreachable!("who had it gave it back before the place in the line")
        };
        Turn { part, _place: place }
    }

    /// There is none while somebody has it or waits for it.
    pub fn try_take(&self) -> Option<Turn<'_, M, T>> {
        let place = self.line.queue.try_acquire(1)?;
        Some(Turn { part: self.part.try_lock().ok()?, _place: place })
    }
}

impl<M: RawMutex> Line<M> {
    async fn wanted(&self) {
        let look = |cx: &mut Context<'_>| {
            self.wishes.lock(|wishes| {
                let mut wishes = wishes.borrow_mut();
                if wishes.count > 0 {
                    return Poll::Ready(());
                }
                wishes.owner.register(cx.waker());
                Poll::Pending
            })
        };
        poll_fn(look).await;
    }

    /// Waits until nobody is before this one.
    async fn first(&self) -> First<'_, M> {
        let _wish = Wish::new(&self.wishes);
        loop {
            if let Ok(place) = self.queue.acquire(1).await {
                return place;
            }
            yield_now().await;
        }
    }
}

/// The part, until this is dropped. Then it rests, and is the next one's.
pub struct Turn<'t, M: RawMutex, T: Rest> {
    part: MutexGuard<'t, M, T>,
    /// Dropped after the part, so that whoever comes next finds it free.
    _place: First<'t, M>,
}

impl<M: RawMutex, T: Rest> Deref for Turn<'_, M, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.part
    }
}

impl<M: RawMutex, T: Rest> DerefMut for Turn<'_, M, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.part
    }
}

impl<M: RawMutex, T: Rest> Drop for Turn<'_, M, T> {
    fn drop(&mut self) {
        self.part.rest();
    }
}
