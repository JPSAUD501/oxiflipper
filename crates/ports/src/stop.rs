// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::{Context, Poll};

use crate::{WakerSlot, apart::begin};

/// Tells a job to stop. Whoever runs the job has one side, and the job looks at the other.
#[derive(Debug, Default)]
pub struct Stop {
    asked: Cell<Asked>,
    waker: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
enum Asked {
    #[default]
    Nothing,
    ToFinish,
    ToStop,
}

/// The job was told to stop, and what it waited for was dropped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stopped;

impl Stop {
    pub const fn new() -> Self {
        Self { asked: Cell::new(Asked::Nothing), waker: WakerSlot::new() }
    }

    /// The key was let go: what is being sent goes out whole, and nothing comes after it.
    pub fn let_go(&self) {
        self.ask(Asked::ToFinish);
    }

    /// Stop now, also in the middle of a code.
    pub fn stop(&self) {
        self.ask(Asked::ToStop);
    }

    /// For the next job, once the last one is over.
    pub fn again(&self) {
        self.asked.set(Asked::Nothing);
    }

    fn ask(&self, asked: Asked) {
        // Whoever runs the job may say it again each time it looks, so only something new wakes.
        if asked > self.asked.get() {
            self.asked.set(asked);
            self.waker.wake();
        }
    }

    /// Whether another round may begin. [`Repeat`](oxiflipper_signal::Repeat) asks this at the end of each code.
    pub fn is_wanted(&self) -> bool {
        self.asked.get() == Asked::Nothing
    }

    /// Whether it has to stop now. What writes to a tag asks this between two blocks, where it leaves nothing by halves.
    pub fn is_stopped(&self) -> bool {
        self.asked.get() == Asked::ToStop
    }

    /// Ready once it has to stop now.
    pub fn poll_stopped(&self, cx: &mut Context<'_>) -> Poll<()> {
        if self.is_stopped() {
            return Poll::Ready(());
        }
        self.waker.register(cx.waker());
        Poll::Pending
    }

    /// Waits for something, and drops it when it is time to stop.
    ///
    /// It takes what makes the future: one that is handed over ready takes its memory twice.
    pub fn race<F: Future>(&self, work: impl FnOnce() -> F) -> impl Future<Output = Result<F::Output, Stopped>> {
        self.race_until(Asked::ToStop, work)
    }

    /// The same, and drops it when the key is let go too. It is for what has no end to wait for, such as being a card.
    pub fn while_wanted<F: Future>(
        &self,
        work: impl FnOnce() -> F,
    ) -> impl Future<Output = Result<F::Output, Stopped>> {
        self.race_until(Asked::ToFinish, work)
    }

    async fn race_until<F: Future>(&self, asked: Asked, work: impl FnOnce() -> F) -> Result<F::Output, Stopped> {
        let mut place = pin!(None);
        let mut future = begin(place.as_mut(), work);
        poll_fn(|cx| {
            if self.asked.get() >= asked {
                return Poll::Ready(Err(Stopped));
            }
            self.waker.register(cx.waker());
            future.as_mut().poll(cx).map(Ok)
        })
        .await
    }
}
