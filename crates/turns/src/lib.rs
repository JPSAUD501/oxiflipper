// SPDX-License-Identifier: GPL-3.0-only

//! How two that need the same part take turns with it. The rules are in docs/architecture/hardware.md.

#![no_std]
#![forbid(unsafe_code)]

use core::{
    cell::RefCell,
    future::poll_fn,
    ops::{Deref, DerefMut},
    task::{Poll, Waker},
};

use embassy_futures::yield_now;
use embassy_sync::{
    blocking_mutex::{Mutex as Shared, raw::RawMutex},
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
    waiting: Shared<M, RefCell<Waiting>>,
}

/// Who is in the line, for one that has the part and gives it to anybody who asks.
struct Waiting {
    count: usize,
    /// The one with the part, when it wants to hear of it.
    owner: Option<Waker>,
}

/// A place in the line, which is given back also by one that waits no more.
struct InLine<'t, M: RawMutex>(&'t Shared<M, RefCell<Waiting>>);

impl<'t, M: RawMutex> InLine<'t, M> {
    fn new(waiting: &'t Shared<M, RefCell<Waiting>>) -> Self {
        let owner = waiting.lock(|waiting| {
            let mut waiting = waiting.borrow_mut();
            waiting.count += 1;
            waiting.owner.take()
        });
        owner.into_iter().for_each(Waker::wake);
        Self(waiting)
    }
}

impl<M: RawMutex> Drop for InLine<'_, M> {
    fn drop(&mut self) {
        self.0.lock(|waiting| waiting.borrow_mut().count -= 1);
    }
}

impl<M: RawMutex, T: Rest> Turns<M, T> {
    /// It is at rest from here on.
    pub fn new(mut part: T) -> Self {
        part.rest();
        let waiting = Shared::new(RefCell::new(Waiting { count: 0, owner: None }));
        Self { queue: FairSemaphore::new(1), part: Mutex::new(part), waiting }
    }

    pub async fn take(&self) -> Turn<'_, M, T> {
        if let Some(turn) = self.try_take() {
            return turn;
        }
        let _in_line = InLine::new(&self.waiting);
        loop {
            if let Ok(place) = self.queue.acquire(1).await
                && let Ok(part) = self.part.try_lock()
            {
                return Turn { part, waiting: &self.waiting, _place: place };
            }
            yield_now().await;
        }
    }

    /// There is none while somebody has it or waits for it.
    pub fn try_take(&self) -> Option<Turn<'_, M, T>> {
        let place = self.queue.try_acquire(1)?;
        Some(Turn { part: self.part.try_lock().ok()?, waiting: &self.waiting, _place: place })
    }
}

/// The part, until this is dropped. Then it rests, and is the next one's.
pub struct Turn<'t, M: RawMutex, T: Rest> {
    part: MutexGuard<'t, M, T>,
    waiting: &'t Shared<M, RefCell<Waiting>>,
    /// Dropped after the part, so that whoever comes next finds it free.
    _place: SemaphoreReleaser<'t, FairSemaphore<M, PLACES>>,
}

impl<'t, M: RawMutex, T: Rest> Turn<'t, M, T> {
    /// Waits until somebody else asks for the part. It is for one that needs it less than anybody, and gives it back then.
    pub fn wanted(&self) -> impl Future<Output = ()> + use<'t, M, T> {
        let waiting = self.waiting;
        poll_fn(move |cx| {
            waiting.lock(|waiting| {
                let mut waiting = waiting.borrow_mut();
                if waiting.count > 0 {
                    return Poll::Ready(());
                }
                waiting.owner = Some(cx.waker().clone());
                Poll::Pending
            })
        })
    }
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
