// SPDX-License-Identifier: GPL-3.0-only

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_storage::Stamp;

/// The same time as that of the [`Clock`], for what runs in an interrupt: it can only read it.
pub trait Ticks: Sync {
    fn now(&self) -> u64;
}

/// The time that passes, and the time of day.
pub trait Clock {
    /// Milliseconds since the device started. It never goes back.
    fn now(&self) -> u64;

    /// The date and time where the person is, which they may change.
    fn date(&self) -> Stamp;

    /// Ready from this moment on, and wakes the one who asked when it comes. Several may wait at once.
    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()>;
}

impl dyn Clock + '_ {
    pub async fn until(&self, moment: u64) {
        poll_fn(|cx| self.poll_until(cx, moment)).await;
    }

    pub async fn sleep(&self, milliseconds: u64) {
        self.until(self.now().saturating_add(milliseconds)).await;
    }

    /// Waits for something, and drops it when it takes longer than this. As [`Stop::race`](crate::Stop::race), it takes
    /// what makes the future.
    pub async fn within<F: Future>(&self, milliseconds: u64, work: impl FnOnce() -> F) -> Option<F::Output> {
        let end = self.now().saturating_add(milliseconds);
        let mut future = pin!(work());
        poll_fn(|cx| match future.as_mut().poll(cx) {
            Poll::Ready(value) => Poll::Ready(Some(value)),
            Poll::Pending => self.poll_until(cx, end).map(|()| None),
        })
        .await
    }
}
