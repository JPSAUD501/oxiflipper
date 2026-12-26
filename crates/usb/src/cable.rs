// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    ops::{Deref, DerefMut},
    task::Poll,
};

use embassy_sync::{
    blocking_mutex::{Mutex, raw::RawMutex},
    waitqueue::MultiWakerRegistration,
};
use oxiflipper_turns::{Rest, Turn, Turns};

/// The one cable, and whose turn it is to be something on it.
///
/// The usual role is the command line. Whoever keeps it takes the cable when nobody else wants it, and lets go when it
/// is recalled. A job that needs another role borrows the cable, and has it before the usual role gets it back.
pub struct Cable<M: RawMutex, T: Rest> {
    turns: Turns<M, T>,
    wishes: Mutex<M, RefCell<Wishes>>,
}

struct Wishes {
    /// How many jobs have the cable or wait for it.
    jobs: usize,
    is_closed: bool,
    bell: MultiWakerRegistration<2>,
}

/// The cable, until this is dropped. Then the computer sees nothing, and the usual role is next.
pub struct Loan<'c, M: RawMutex, T: Rest> {
    turn: Turn<'c, M, T>,
    /// Dropped after the turn.
    _wish: Wish<'c, M, T>,
}

struct Wish<'c, M: RawMutex, T: Rest>(&'c Cable<M, T>);

impl<M: RawMutex, T: Rest> Cable<M, T> {
    pub fn new(part: T) -> Self {
        let wishes = Wishes { jobs: 0, is_closed: false, bell: MultiWakerRegistration::new() };
        Self { turns: Turns::new(part), wishes: Mutex::new(RefCell::new(wishes)) }
    }

    /// For a job. The usual role lets go when it is recalled, and another job when it is done.
    pub async fn borrow(&self) -> Loan<'_, M, T> {
        let wish = Wish::new(self);
        Loan { turn: self.turns.take().await, _wish: wish }
    }

    /// For the usual role, which has to end with [`recalled`](Self::recalled).
    pub async fn idle(&self) -> Turn<'_, M, T> {
        loop {
            self.until(|wishes| !wishes.want_it()).await;
            let turn = self.turns.take().await;
            // One can ask while this waits for its turn.
            if !self.wishes.lock(|wishes| wishes.borrow().want_it()) {
                return turn;
            }
        }
    }

    /// Ends when the usual role has to let go.
    pub async fn recalled(&self) {
        self.until(Wishes::want_it).await;
    }

    /// Ends when the device is locked, if the person did not allow the command line then. A job looks for it when one of
    /// its ports is the command line, because [`recalled`](Self::recalled) says nothing to it.
    pub async fn closed(&self) {
        self.until(|wishes| wishes.is_closed).await;
    }

    /// Takes the usual role away while the device is locked, if the person did not allow it there. A job that is under
    /// way goes on: the person started it.
    pub fn close(&self, is_closed: bool) {
        self.wish(|wishes| wishes.is_closed = is_closed);
    }

    fn wish(&self, change: impl FnOnce(&mut Wishes)) {
        self.wishes.lock(|wishes| {
            let mut wishes = wishes.borrow_mut();
            change(&mut wishes);
            wishes.bell.wake();
        });
    }

    async fn until(&self, is_so: impl Fn(&Wishes) -> bool) {
        poll_fn(|context| {
            self.wishes.lock(|wishes| {
                let mut wishes = wishes.borrow_mut();
                if is_so(&wishes) {
                    return Poll::Ready(());
                }
                wishes.bell.register(context.waker());
                Poll::Pending
            })
        })
        .await;
    }
}

impl Wishes {
    /// The usual role has to be away: for a job, or for nobody.
    fn want_it(&self) -> bool {
        self.jobs > 0 || self.is_closed
    }
}

impl<'c, M: RawMutex, T: Rest> Wish<'c, M, T> {
    fn new(cable: &'c Cable<M, T>) -> Self {
        cable.wish(|wishes| wishes.jobs += 1);
        Self(cable)
    }
}

impl<M: RawMutex, T: Rest> Drop for Wish<'_, M, T> {
    fn drop(&mut self) {
        self.0.wish(|wishes| wishes.jobs -= 1);
    }
}

impl<M: RawMutex, T: Rest> Deref for Loan<'_, M, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.turn
    }
}

impl<M: RawMutex, T: Rest> DerefMut for Loan<'_, M, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.turn
    }
}
