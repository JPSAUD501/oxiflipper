// SPDX-License-Identifier: GPL-3.0-only

//! How two that need the same part take turns with it. The rules are in docs/architecture/hardware.md.

#![no_std]
#![forbid(unsafe_code)]

use core::ops::{Deref, DerefMut};

use embassy_futures::yield_now;
use embassy_sync::{
    blocking_mutex::raw::RawMutex,
    mutex::{Mutex, MutexGuard},
    semaphore::{FairSemaphore, Semaphore, SemaphoreReleaser},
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
    /// Embassy's mutex remembers only one that waits, and two would wake each other without end.
    queue: FairSemaphore<M, PLACES>,
    part: Mutex<M, T>,
}

impl<M: RawMutex, T: Rest> Turns<M, T> {
    /// It is at rest from here on.
    pub fn new(mut part: T) -> Self {
        part.rest();
        Self { queue: FairSemaphore::new(1), part: Mutex::new(part) }
    }

    pub async fn take(&self) -> Turn<'_, M, T> {
        loop {
            if let Ok(place) = self.queue.acquire(1).await
                && let Ok(part) = self.part.try_lock()
            {
                return Turn { part, _place: place };
            }
            yield_now().await;
        }
    }

    /// There is none while somebody has it or waits for it.
    pub fn try_take(&self) -> Option<Turn<'_, M, T>> {
        let place = self.queue.try_acquire(1)?;
        Some(Turn { part: self.part.try_lock().ok()?, _place: place })
    }
}

/// The part, until this is dropped. Then it rests, and is the next one's.
pub struct Turn<'t, M: RawMutex, T: Rest> {
    part: MutexGuard<'t, M, T>,
    /// Dropped after the part, so that whoever comes next finds it free.
    _place: SemaphoreReleaser<'t, FairSemaphore<M, PLACES>>,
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
